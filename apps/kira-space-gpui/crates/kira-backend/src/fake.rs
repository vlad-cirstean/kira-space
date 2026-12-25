//! An in-memory [`Backend`] for tests: answers from a table, records what the app did, pushes
//! events and plays the other end of streams.

use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use kira_wire::hostcall::{CloseAction, CloseAnswer, OsEvent, WindowState};
use kira_wire::{Channel, Json, Method};
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::backend::{
    Backend, BackendGone, Call, CallError, Reply, Stream, StreamError, StreamSink,
};
use crate::host::{self, HostCalls, HostResult, codes, wire_error};
use crate::message::{Event, Events, StreamName};

type Handler = Arc<dyn Fn(Json) -> HostResult<Json> + Send + Sync>;

#[derive(Clone)]
enum Answer {
    Handler(Handler),
    /// Stays in flight until it is cancelled or the backend exits.
    Hold,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FakeCall {
    pub method: String,
    pub args: Json,
}

/// A call that waits for [`Fake::answer`], once [`Fake::answer_later`] is on.
#[derive(Clone, Debug, PartialEq)]
pub struct OpenCall {
    pub id: u64,
    pub method: String,
    pub args: Json,
}

#[derive(Default)]
struct OpenCalls {
    on: bool,
    waiting: BTreeMap<u64, async_channel::Sender<Reply>>,
    /// Made and not yet taken.
    made: Vec<OpenCall>,
    /// Dropped by the app and not yet taken.
    cancelled: Vec<u64>,
}

/// The backend's end of a stream the app opened. Dropping it closes the app's side.
pub struct FakeStream {
    pub name: StreamName,
    /// What the app sent; closes when the app drops its stream.
    pub received: async_channel::Receiver<Vec<u8>>,
    to_app: async_channel::Sender<Vec<u8>>,
}

impl FakeStream {
    pub fn send(&self, message: Vec<u8>) -> Result<(), StreamError> {
        self.to_app
            .try_send(message)
            .map_err(|_| StreamError::Closed)
    }
}

struct FakeSink(async_channel::Sender<Vec<u8>>);

impl StreamSink for FakeSink {
    fn send(&self, message: Vec<u8>) -> Result<(), StreamError> {
        self.0.try_send(message).map_err(|_| StreamError::Closed)
    }

    fn close(&self) {
        self.0.close();
    }
}

#[derive(Default)]
struct State {
    answers: HashMap<String, Answer>,
    calls: Vec<FakeCall>,
    held: HashMap<u64, (String, async_channel::Sender<Reply>)>,
    cancelled: Vec<String>,
    open: OpenCalls,
    events: Option<async_channel::Sender<Event>>,
    host: Option<Arc<dyn HostCalls>>,
    windows: Vec<WindowState>,
    os: Vec<OsEvent>,
    close_action: CloseAction,
    quits: usize,
    gone: Option<BackendGone>,
}

pub struct Fake {
    state: Arc<Mutex<State>>,
    events: Events,
    opened: (
        async_channel::Sender<FakeStream>,
        async_channel::Receiver<FakeStream>,
    ),
}

/// Call numbers never repeat in one process, whichever fake made the call.
fn next_call() -> u64 {
    static IDS: AtomicU64 = AtomicU64::new(1);
    IDS.fetch_add(1, Ordering::Relaxed)
}

fn lock(state: &Mutex<State>) -> MutexGuard<'_, State> {
    state.lock().unwrap_or_else(PoisonError::into_inner)
}

fn handler<A: DeserializeOwned + 'static, R: Serialize + 'static>(
    method: Method<A, R>,
    answer: impl Fn(A) -> HostResult<R> + Send + Sync + 'static,
) -> Handler {
    Arc::new(move |args| host::run(method, args, &answer))
}

impl Fake {
    pub fn new() -> Arc<Self> {
        let (tx, events) = async_channel::unbounded();
        Arc::new(Self {
            state: Arc::new(Mutex::new(State {
                events: Some(tx),
                close_action: CloseAction::CLOSE,
                ..State::default()
            })),
            events,
            opened: async_channel::unbounded(),
        })
    }

    /// Answers `method` with what `answer` returns. A method without an entry is unknown.
    pub fn on<A: DeserializeOwned + 'static, R: Serialize + 'static>(
        &self,
        method: Method<A, R>,
        answer: impl Fn(A) -> HostResult<R> + Send + Sync + 'static,
    ) {
        lock(&self.state).answers.insert(
            method.name().into(),
            Answer::Handler(handler(method, answer)),
        );
    }

    /// Leaves calls of `method` unanswered.
    pub fn hold<A, R>(&self, method: Method<A, R>) {
        lock(&self.state)
            .answers
            .insert(method.name().into(), Answer::Hold);
    }

    /// From now on a method without an entry stays open until [`Fake::answer`].
    pub fn answer_later(&self) {
        lock(&self.state).open.on = true;
    }

    /// The open calls made since the last take, in order.
    pub fn take_calls(&self) -> Vec<OpenCall> {
        std::mem::take(&mut lock(&self.state).open.made)
    }

    /// Open calls the app dropped since the last take.
    pub fn take_cancelled(&self) -> Vec<u64> {
        std::mem::take(&mut lock(&self.state).open.cancelled)
    }

    /// Open calls still waiting for an answer.
    pub fn open_calls(&self) -> Vec<u64> {
        lock(&self.state).open.waiting.keys().copied().collect()
    }

    /// Answers one open call. `false` when the app dropped it or it was answered before.
    pub fn answer(&self, id: u64, result: HostResult<Json>) -> bool {
        let Some(reply) = lock(&self.state).open.waiting.remove(&id) else {
            return false;
        };
        let value = result.map_err(CallError::Remote).and_then(|value| {
            serde_json::to_vec(&value).map_err(|error| CallError::Encode(error.to_string()))
        });
        reply.try_send(value).is_ok()
    }

    pub fn calls(&self) -> Vec<FakeCall> {
        lock(&self.state).calls.clone()
    }

    /// Methods of the held calls the app dropped.
    pub fn cancelled(&self) -> Vec<String> {
        lock(&self.state).cancelled.clone()
    }

    pub fn emit(&self, event: Event) {
        if let Some(events) = &lock(&self.state).events {
            events.try_send(event).ok();
        }
    }

    /// An event for all windows.
    pub fn publish<T: Serialize>(
        &self,
        channel: Channel<T>,
        payload: &T,
    ) -> serde_json::Result<()> {
        self.emit(Event {
            channel: channel.name().into(),
            window: None,
            focused: false,
            payload: serde_json::to_value(payload)?,
        });
        Ok(())
    }

    /// The streams the app opens, in order.
    pub fn streams(&self) -> async_channel::Receiver<FakeStream> {
        self.opened.1.clone()
    }

    /// Every window report, close requests included.
    pub fn windows(&self) -> Vec<WindowState> {
        lock(&self.state).windows.clone()
    }

    /// Every OS event, in order.
    pub fn os_events(&self) -> Vec<OsEvent> {
        lock(&self.state).os.clone()
    }

    /// What `request_close` answers; `close` by default.
    pub fn set_close_action(&self, action: CloseAction) {
        lock(&self.state).close_action = action;
    }

    pub fn quits(&self) -> usize {
        lock(&self.state).quits
    }

    /// Makes a host call the way the backend does.
    pub fn host_call<A: Serialize, R: DeserializeOwned>(
        &self,
        method: Method<A, R>,
        args: A,
    ) -> HostResult<R> {
        let server = lock(&self.state).host.clone();
        let args = serde_json::to_value(args)
            .map_err(|error| wire_error(codes::INTERNAL, error.to_string()))?;
        let value = host::answer(server.as_deref(), method.name(), args)?;
        serde_json::from_value(value)
            .map_err(|error| wire_error(codes::INTERNAL, error.to_string()))
    }

    /// Ends the backend: held calls fail and events close.
    pub fn exit(&self, reason: &str) {
        let gone = BackendGone {
            reason: reason.into(),
            stderr: String::new(),
        };
        let (held, open) = {
            let mut state = lock(&self.state);
            state.gone = Some(gone.clone());
            state.events = None;
            (
                std::mem::take(&mut state.held),
                std::mem::take(&mut state.open.waiting),
            )
        };
        for reply in held
            .into_values()
            .map(|(_, reply)| reply)
            .chain(open.into_values())
        {
            reply
                .try_send(Err(CallError::BackendGone(gone.clone())))
                .ok();
        }
    }
}

impl Fake {
    fn unanswered(&self, method: &str, args: Json) -> Call<Json> {
        let mut state = lock(&self.state);
        if !state.open.on {
            return Call::ready(Err(CallError::Remote(wire_error(
                codes::UNKNOWN_METHOD,
                format!("the fake has no answer for {method}"),
            ))));
        }
        let id = next_call();
        let (tx, rx) = async_channel::bounded(1);
        state.open.waiting.insert(id, tx);
        state.open.made.push(OpenCall {
            id,
            method: method.into(),
            args,
        });
        let state = self.state.clone();
        Call::new(
            rx,
            Box::new(move || {
                let mut state = lock(&state);
                if state.open.waiting.remove(&id).is_some() {
                    state.open.cancelled.push(id);
                }
            }),
        )
    }
}

impl Backend for Fake {
    fn call_raw(&self, method: &str, args: Json) -> Call<Json> {
        let answer = {
            let mut state = lock(&self.state);
            if let Some(gone) = &state.gone {
                return Call::ready(Err(CallError::BackendGone(gone.clone())));
            }
            state.calls.push(FakeCall {
                method: method.into(),
                args: args.clone(),
            });
            state.answers.get(method).cloned()
        };
        match answer {
            Some(Answer::Handler(answer)) => match answer(args) {
                Ok(value) => Call::<Json>::answered(&value),
                Err(error) => Call::ready(Err(CallError::Remote(error))),
            },
            Some(Answer::Hold) => {
                let id = next_call();
                let (tx, rx) = async_channel::bounded(1);
                lock(&self.state).held.insert(id, (method.into(), tx));
                let state = self.state.clone();
                Call::new(
                    rx,
                    Box::new(move || {
                        let mut state = lock(&state);
                        if let Some((method, _)) = state.held.remove(&id) {
                            state.cancelled.push(method);
                        }
                    }),
                )
            }
            None => self.unanswered(method, args),
        }
    }

    fn events(&self) -> Events {
        self.events.clone()
    }

    fn open_stream(&self, name: StreamName) -> Result<Stream, CallError> {
        if let Some(gone) = &lock(&self.state).gone {
            return Err(CallError::BackendGone(gone.clone()));
        }
        let (from_app, received) = async_channel::unbounded();
        let (to_app, inbound) = async_channel::unbounded();
        self.opened
            .0
            .try_send(FakeStream {
                name,
                received,
                to_app,
            })
            .ok();
        Ok(Stream::new(Box::new(FakeSink(from_app)), inbound))
    }

    fn serve_host(&self, calls: Arc<dyn HostCalls>) {
        lock(&self.state).host = Some(calls);
    }

    fn report_window(&self, state: WindowState) {
        lock(&self.state).windows.push(state);
    }

    fn report_os(&self, event: OsEvent) {
        lock(&self.state).os.push(event);
    }

    fn is_gone(&self) -> bool {
        lock(&self.state).gone.is_some()
    }

    fn request_close(&self, key: &str) -> Call<CloseAnswer> {
        let mut state = lock(&self.state);
        state.windows.push(WindowState {
            event: kira_wire::hostcall::WindowEvent::CLOSING,
            key: key.into(),
            ..WindowState::default()
        });
        let answer = CloseAnswer {
            action: state.close_action.clone(),
        };
        match serde_json::to_value(answer) {
            Ok(value) => Call::<Json>::answered(&value).typed(),
            Err(error) => Call::ready(Err(CallError::Encode(error.to_string()))),
        }
    }

    fn quit(&self) {
        lock(&self.state).quits += 1;
    }

    fn shutdown(&self) {
        self.exit("the backend was shut down");
    }
}

/// Host calls for tests: each is recorded and answered with the empty result, unless `on` says
/// otherwise.
#[derive(Default)]
pub struct FakeHost {
    answers: Mutex<HashMap<&'static str, Handler>>,
    calls: Mutex<Vec<FakeCall>>,
}

impl FakeHost {
    pub fn on<A: DeserializeOwned + 'static, R: Serialize + 'static>(
        &self,
        method: Method<A, R>,
        answer: impl Fn(A) -> HostResult<R> + Send + Sync + 'static,
    ) {
        self.answers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(method.name(), handler(method, answer));
    }

    pub fn calls(&self) -> Vec<FakeCall> {
        self.calls
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    pub(crate) fn handle<A: Serialize, R: DeserializeOwned + Default>(
        &self,
        method: Method<A, R>,
        args: A,
    ) -> HostResult<R> {
        let internal = |error: serde_json::Error| wire_error(codes::INTERNAL, error.to_string());
        let args = serde_json::to_value(args).map_err(internal)?;
        self.calls
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(FakeCall {
                method: method.name().into(),
                args: args.clone(),
            });
        let answer = self
            .answers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(method.name())
            .cloned();
        match answer {
            Some(answer) => serde_json::from_value(answer(args)?).map_err(internal),
            None => Ok(R::default()),
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn open() -> Arc<Fake> {
        let fake = Fake::new();
        fake.answer_later();
        fake
    }

    /// Answer against cancel, order of answers, and the backend ending under open calls.
    #[test]
    fn open_calls() {
        let fake = open();
        let dropped = fake.call_raw("A.drop", json!([]));
        let first = fake.call_raw("A.first", json!([1]));
        let second = fake.call_raw("A.second", json!([2]));
        let ids: Vec<u64> = fake.take_calls().iter().map(|call| call.id).collect();
        assert_eq!(fake.open_calls(), ids);
        assert!(fake.take_calls().is_empty());

        drop(dropped);
        assert_eq!(fake.take_cancelled(), ids[..1]);
        assert!(!fake.answer(ids[0], Ok(json!(0))));

        assert!(fake.answer(ids[2], Ok(json!("two"))));
        assert!(!fake.answer(ids[2], Ok(json!("again"))));
        assert!(fake.answer(ids[1], Err(wire_error("E_X", "no"))));
        assert_eq!(second.typed::<String>().wait_blocking(), Ok("two".into()));
        assert_eq!(
            first.wait_blocking(),
            Err(CallError::Remote(wire_error("E_X", "no")))
        );
        assert!(fake.take_cancelled().is_empty());

        let pending = fake.call_raw("A.pending", json!([]));
        fake.exit("gone");
        assert!(fake.open_calls().is_empty());
        assert!(matches!(
            pending.wait_blocking(),
            Err(CallError::BackendGone(_))
        ));
    }
}
