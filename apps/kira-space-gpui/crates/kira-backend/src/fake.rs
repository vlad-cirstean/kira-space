//! An in-memory [`Backend`] for tests: answers from a table, records what the app did, pushes
//! events and plays the other end of streams.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use kira_wire::hostcall::{CloseAction, CloseAnswer, WindowState};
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
    events: Option<async_channel::Sender<Event>>,
    host: Option<Arc<dyn HostCalls>>,
    windows: Vec<WindowState>,
    close_action: CloseAction,
    quits: usize,
    gone: Option<BackendGone>,
}

pub struct Fake {
    state: Arc<Mutex<State>>,
    ids: AtomicU64,
    events: Events,
    opened: (
        async_channel::Sender<FakeStream>,
        async_channel::Receiver<FakeStream>,
    ),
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
            ids: AtomicU64::new(1),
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
        let held = {
            let mut state = lock(&self.state);
            state.gone = Some(gone.clone());
            state.events = None;
            std::mem::take(&mut state.held)
        };
        for (_, reply) in held.into_values() {
            reply
                .try_send(Err(CallError::BackendGone(gone.clone())))
                .ok();
        }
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
                let id = self.ids.fetch_add(1, Ordering::Relaxed);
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
            None => Call::ready(Err(CallError::Remote(wire_error(
                codes::UNKNOWN_METHOD,
                format!("the fake has no answer for {method}"),
            )))),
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
