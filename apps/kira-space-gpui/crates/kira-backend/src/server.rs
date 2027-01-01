//! The protocol's other end: [`serve`] puts any [`Backend`] on a pair of pipes, for a program the
//! client of [`start`](crate::start) runs. One thread reads, one writes, one waits for all calls,
//! and each stream has a thread per direction, so nothing slow holds up the reader.

use kira_base::sync::lock;
use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::pin::pin;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use futures_util::future::{AbortHandle, Abortable, BoxFuture, Either, select};
use futures_util::{FutureExt, StreamExt};
use kira_wire::hostcall::WindowEvent;
use kira_wire::{Json, Method, SCHEMA_HASH};
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::backend::{
    Backend, Call, CallError, MAX_JSON_MESSAGE, Reply, Stream, result_limit, stream_lane,
};
use crate::frame::{Lane, PROTOCOL};
use crate::host::{HostCancel, HostResult, codes, wire_error};
use crate::inbound::Inbound;
use crate::message::{Control, RESULT_PREFIX, StreamName, WireError};
use crate::outbound::{Key, Outbound};
use crate::pump::{Pump, block_on};

/// How long the end waits for answers and for queued frames to leave.
const DRAIN: Duration = Duration::from_secs(2);
/// What a stream holds that the backend has not taken before it is closed.
const INBOX_LIMIT: usize = 128 << 20;

type Job = BoxFuture<'static, ()>;

/// Why serving ends.
enum End {
    /// The input ended, or the connection broke.
    Connection(Result<(), String>),
    /// The backend's events closed: it is gone.
    Backend,
}

#[derive(Default)]
struct Hosts {
    pending: HashMap<u64, async_channel::Sender<HostResult<Json>>>,
    gone: bool,
}

struct InFlight {
    /// Drops the call without an answer: the connection is gone.
    abort: AbortHandle,
    /// Cancels the call; its answer still leaves.
    cancel: Option<async_channel::Sender<()>>,
}

struct ServedStream {
    name: StreamName,
    stream: Arc<Stream>,
    inbox: async_channel::Sender<Vec<u8>>,
    /// The bytes in `inbox`.
    queued: Arc<AtomicUsize>,
}

struct Shared {
    outbound: Outbound,
    hosts: Mutex<Hosts>,
    calls: Mutex<HashMap<u64, InFlight>>,
    streams: Mutex<HashMap<u64, ServedStream>>,
    jobs: async_channel::Sender<Job>,
    /// Numbers this side's messages: host calls and events.
    ids: AtomicU64,
}

fn wire(error: CallError) -> WireError {
    match error {
        CallError::Remote(error) => error,
        CallError::BackendGone(gone) => wire_error(codes::UNAVAILABLE, gone.reason),
        CallError::TooLarge => wire_error(codes::TOO_LARGE, error.to_string()),
        CallError::Encode(_) | CallError::Decode(_) => {
            wire_error(codes::INTERNAL, error.to_string())
        }
    }
}

impl Shared {
    fn send(&self, key: Key, lane: Lane, id: u64, message: &Control) {
        // A control message of this side always encodes.
        if let Ok(payload) = serde_json::to_vec(message) {
            self.outbound.json(key, lane, id, payload);
        }
    }

    /// Answers call `id` once the backend does, after the events it sent before.
    fn answer<R: Send + 'static>(
        self: &Arc<Self>,
        id: u64,
        limit: usize,
        call: Call<R>,
        events: &Pump,
    ) {
        let call = call.after(events.clone());
        let (abort, registration) = AbortHandle::new_pair();
        let (cancel, cancelled) = async_channel::bounded(1);
        let in_flight = InFlight {
            abort,
            cancel: Some(cancel),
        };
        lock(&self.calls).insert(id, in_flight);
        let shared = self.clone();
        let work = async move {
            let cancelled = async {
                // A dropped sender is no cancel.
                if cancelled.recv().await.is_err() {
                    std::future::pending::<()>().await;
                }
            };
            let reply = call.raw_unless(cancelled).await.unwrap_or_else(|| {
                let error = wire_error(codes::CANCELLED, "the call was cancelled");
                Err(CallError::Remote(error))
            });
            shared.settle(id, limit, reply);
        };
        // It fails only once serving ends, which drops the call.
        self.jobs
            .try_send(Box::pin(Abortable::new(work, registration).map(drop)))
            .ok();
    }

    fn settle(&self, id: u64, limit: usize, reply: Reply) {
        lock(&self.calls).remove(&id);
        let value = reply.map_err(wire).and_then(|value| {
            let size = RESULT_PREFIX.len() + value.len() + 1;
            if size > limit {
                return Err(wire_error(
                    codes::INTERNAL,
                    format!("result of {size} bytes is over the {limit} limit"),
                ));
            }
            let mut payload = Vec::with_capacity(size);
            payload.extend_from_slice(RESULT_PREFIX);
            payload.extend_from_slice(&value);
            payload.push(b'}');
            Ok(payload)
        });
        match value {
            Ok(payload) => self
                .outbound
                .json(Key::Call(id), Lane::Control, id, payload),
            Err(error) => self.send(Key::Call(id), Lane::Control, id, &Control::Error { error }),
        }
    }

    /// Every call is answered, a cancelled one too: the client waits for it.
    fn cancel(&self, id: u64) {
        let cancel = lock(&self.calls)
            .get_mut(&id)
            .and_then(|call| call.cancel.take());
        if let Some(cancel) = cancel {
            // It fails only once the call is answered.
            cancel.try_send(()).ok();
        }
    }

    fn tell_closed(&self, id: u64, name: StreamName) {
        if let Ok(payload) = serde_json::to_vec(&Control::Close { stream: name }) {
            self.outbound.close_stream(id, payload);
        }
    }

    fn open(self: &Arc<Self>, backend: &Arc<dyn Backend>, id: u64, name: StreamName) {
        let Ok(stream) = backend.open_stream(name) else {
            return self.tell_closed(id, name);
        };
        let stream = Arc::new(stream);
        let (inbox, outbox) = async_channel::unbounded::<Vec<u8>>();
        let queued = Arc::new(AtomicUsize::new(0));
        let served = ServedStream {
            name,
            stream: stream.clone(),
            inbox,
            queued: queued.clone(),
        };
        lock(&self.streams).insert(id, served);

        let to_backend = stream.clone();
        let sends = std::thread::Builder::new()
            .name("serve-stream-in".into())
            .spawn(move || {
                // A closed inbox still gives what it holds.
                while let Ok(message) = outbox.recv_blocking() {
                    queued.fetch_sub(message.len(), Ordering::Relaxed);
                    if to_backend.send(message).is_err() {
                        break;
                    }
                }
                to_backend.close();
            });
        let shared = self.clone();
        let lane = stream_lane(name);
        let receives = std::thread::Builder::new()
            .name("serve-stream-out".into())
            .spawn(move || {
                while let Some(message) = stream.recv_blocking() {
                    if shared.outbound.stream(lane, id, message).is_err() {
                        break;
                    }
                }
                // Gone already when the client closed it.
                if lock(&shared.streams).remove(&id).is_some() {
                    shared.tell_closed(id, name);
                }
            });
        if sends.is_err() || receives.is_err() {
            self.drop_stream(id);
        }
    }

    /// Closes a stream from this side at once.
    fn drop_stream(&self, id: u64) {
        let served = lock(&self.streams).remove(&id);
        if let Some(served) = served {
            served.stream.close();
            self.tell_closed(id, served.name);
        }
    }

    fn deliver(&self, lane: Lane, id: u64, message: Vec<u8>) {
        let overflow = {
            let streams = lock(&self.streams);
            let Some(served) = streams
                .get(&id)
                .filter(|served| stream_lane(served.name) == lane)
            else {
                return;
            };
            let size = message.len();
            let overflow = served.queued.fetch_add(size, Ordering::Relaxed) + size > INBOX_LIMIT;
            if !overflow {
                // It fails only when the stream's send ended.
                served.inbox.try_send(message).ok();
            }
            overflow
        };
        if overflow {
            self.drop_stream(id);
        }
    }

    /// Acts on one message; `Err` is a protocol breach that ends the connection.
    fn receive(
        self: &Arc<Self>,
        backend: &Arc<dyn Backend>,
        events: &Pump,
        lane: Lane,
        id: u64,
        payload: Vec<u8>,
    ) -> Result<(), String> {
        let parse = || {
            serde_json::from_slice::<Control>(&payload)
                .map_err(|error| format!("bad {lane:?} message: {error}"))
        };
        match lane {
            Lane::Control => match parse()? {
                Control::Call { method, args } => {
                    let limit = result_limit(&method);
                    self.answer(id, limit, backend.call_raw(&method, args), events);
                }
                Control::Cancel => self.cancel(id),
                Control::Window(state) if state.event == WindowEvent::CLOSING => {
                    self.answer(
                        id,
                        MAX_JSON_MESSAGE,
                        backend.request_close(&state.key),
                        events,
                    );
                }
                Control::Window(state) => backend.report_window(state),
                Control::Os(event) => backend.report_os(event),
                Control::Quit => backend.quit(),
                Control::Open { stream } => self.open(backend, id, stream),
                Control::Close { .. } => {
                    // Its send thread closes it once the inbox is empty.
                    lock(&self.streams).remove(&id);
                }
                other => return Err(format!("unexpected control message {other:?}")),
            },
            Lane::Host => {
                let answer = match parse()? {
                    Control::Result { value } => Ok(value),
                    Control::Error { error } => Err(error),
                    other => return Err(format!("unexpected host message {other:?}")),
                };
                if let Some(waiter) = lock(&self.hosts).pending.remove(&id) {
                    waiter.try_send(answer).ok();
                }
            }
            Lane::Engine | Lane::GitGraph => self.deliver(lane, id, payload),
            Lane::Event => return Err("an event from the client".into()),
        }
        Ok(())
    }

    /// Ends every waiting host call, and refuses new ones.
    fn drop_hosts(&self) {
        let mut hosts = lock(&self.hosts);
        hosts.gone = true;
        hosts.pending.clear();
    }
}

/// The client's desktop, seen from the served side. A call blocks until the client answers, the
/// connection ends or the handle's cancel does.
#[derive(Clone)]
pub struct RemoteHost {
    shared: Arc<Shared>,
    cancel: HostCancel,
}

impl RemoteHost {
    fn new(shared: Arc<Shared>) -> Self {
        Self {
            shared,
            cancel: HostCancel::default(),
        }
    }

    /// This handle, whose calls `cancel` ends: the client is told to give them up.
    pub fn until(&self, cancel: &HostCancel) -> Self {
        Self {
            shared: self.shared.clone(),
            cancel: cancel.clone(),
        }
    }

    /// A host call by name, for what [`HostCalls`](crate::HostCalls) does not list.
    pub fn call_raw(&self, method: &str, args: Json) -> HostResult<Json> {
        let gone = || {
            wire_error(
                codes::UNAVAILABLE,
                format!("{method}: the desktop shell is gone"),
            )
        };
        let cancelled = || wire_error(codes::CANCELLED, format!("{method}: cancelled"));
        if self.cancel.is_cancelled() {
            return Err(cancelled());
        }
        let shared = &self.shared;
        let message = Control::Call {
            method: method.to_owned(),
            args,
        };
        let payload = serde_json::to_vec(&message)
            .map_err(|error| wire_error(codes::INTERNAL, error.to_string()))?;
        if payload.len() > MAX_JSON_MESSAGE {
            return Err(wire_error(
                codes::TOO_LARGE,
                format!("{method}: arguments too large"),
            ));
        }
        let id = shared.ids.fetch_add(1, Ordering::Relaxed);
        let (answer, waiting) = async_channel::bounded(1);
        {
            let mut hosts = lock(&shared.hosts);
            if hosts.gone {
                return Err(gone());
            }
            hosts.pending.insert(id, answer);
        }
        shared.outbound.json(Key::Host(id), Lane::Host, id, payload);
        let (answered, ended) = (pin!(waiting.recv()), pin!(self.cancel.cancelled()));
        let first = block_on(select(answered, ended));
        match first {
            Either::Left((answer, _)) => answer.unwrap_or_else(|_| Err(gone())),
            Either::Right(_) => {
                // Not pending any more: its answer is here, or the connection is gone.
                if lock(&shared.hosts).pending.remove(&id).is_some()
                    && let Ok(payload) = serde_json::to_vec(&Control::Cancel)
                {
                    shared
                        .outbound
                        .cancel(Key::Host(id), Lane::Host, id, payload);
                }
                Err(cancelled())
            }
        }
    }

    pub(crate) fn ask<A: Serialize, R: DeserializeOwned>(
        &self,
        method: Method<A, R>,
        args: A,
    ) -> HostResult<R> {
        let internal = |error: String| wire_error(codes::INTERNAL, error);
        let args = serde_json::to_value(args).map_err(|error| internal(error.to_string()))?;
        let value = self.call_raw(method.name(), args)?;
        kira_wire::decode(value).map_err(|error| internal(error.to_string()))
    }
}

/// A backend on pipes. [`Served::wait`] sees it to its end.
#[must_use = "only `wait` ends it in order"]
pub struct Served {
    shared: Arc<Shared>,
    events: Pump,
    ended: mpsc::Receiver<End>,
    answered: mpsc::Receiver<()>,
    written: mpsc::Receiver<()>,
}

impl Served {
    pub fn host(&self) -> RemoteHost {
        RemoteHost::new(self.shared.clone())
    }

    /// Blocks until the input ends or the backend is gone, then sends what is queued. `Err` says
    /// how the connection broke. Shutting the backend down is the caller's.
    pub fn wait(self) -> Result<(), String> {
        // Every sender gone would mean the threads ended without a word.
        let end = self.ended.recv().unwrap_or(End::Backend);
        let shared = &self.shared;
        if matches!(end, End::Connection(_)) {
            lock(&shared.calls)
                .values()
                .for_each(|call| call.abort.abort());
        }
        shared.jobs.close();
        // A timeout leaves the rest unanswered.
        self.answered.recv_timeout(DRAIN).ok();
        self.events.drain();
        shared.drop_hosts();
        let streams = std::mem::take(&mut *lock(&shared.streams));
        streams.values().for_each(|served| served.stream.close());
        shared.outbound.finish();
        self.written.recv_timeout(DRAIN).ok();
        match end {
            End::Connection(result) => result,
            End::Backend => Ok(()),
        }
    }
}

/// The client's hello, which it sends first.
fn greeted<R: Read>(from: &mut Inbound<R>) -> Result<(), String> {
    let (lane, _, payload) = match from.next() {
        Ok(Some(message)) => message,
        Ok(None) => return Err("the input ended before the hello".into()),
        Err(error) => return Err(error.to_string()),
    };
    match serde_json::from_slice(&payload) {
        Ok(Control::Hello {
            protocol, schema, ..
        }) if lane == Lane::Control => {
            if protocol == PROTOCOL && schema == SCHEMA_HASH {
                Ok(())
            } else {
                Err(format!(
                    "the client speaks protocol {protocol} with schema {schema}"
                ))
            }
        }
        _ => Err("the first message was no hello".into()),
    }
}

fn thread(name: &str, run: impl FnOnce() + Send + 'static) -> io::Result<()> {
    std::thread::Builder::new()
        .name(name.into())
        .spawn(run)
        .map(drop)
}

/// Serves `backend` to the client on `input` and `output`, greeting it as `app_version`. The
/// backend's host calls go to the client. Nothing else may receive the backend's events.
pub fn serve(
    backend: Arc<dyn Backend>,
    input: impl Read + Send + 'static,
    output: impl Write + Send + 'static,
    app_version: impl Into<String>,
) -> io::Result<Served> {
    let (jobs, queued) = async_channel::unbounded::<Job>();
    let shared = Arc::new(Shared {
        outbound: Outbound::default(),
        hosts: Mutex::default(),
        calls: Mutex::default(),
        streams: Mutex::default(),
        jobs,
        ids: AtomicU64::new(1),
    });
    let hello = Control::Hello {
        protocol: PROTOCOL,
        schema: SCHEMA_HASH.into(),
        app: app_version.into(),
    };
    shared.send(Key::Call(0), Lane::Control, 0, &hello);

    let events = {
        let shared = shared.clone();
        Pump::to(backend.events(), move |event| {
            // Go's limit: one too large is dropped.
            match serde_json::to_vec(&event) {
                Ok(payload) if payload.len() <= MAX_JSON_MESSAGE => {
                    let id = shared.ids.fetch_add(1, Ordering::Relaxed);
                    shared.outbound.event(id, payload);
                }
                _ => {}
            }
            true
        })
    };
    backend.serve_host(Arc::new(RemoteHost::new(shared.clone())));

    let (end, ended) = mpsc::channel();
    let (answers_done, answered) = mpsc::channel();
    let (writes_done, written) = mpsc::channel();

    let (writer, broken) = (shared.clone(), end.clone());
    thread("serve-writer", move || {
        if let Err(error) = writer.outbound.write_to(output) {
            writer.outbound.close();
            writer.drop_hosts();
            let error = format!("write to the client: {error}");
            broken.send(End::Connection(Err(error))).ok();
        }
        writes_done.send(()).ok();
    })?;
    thread("serve-answers", move || {
        block_on(
            Box::pin(queued)
                .buffer_unordered(usize::MAX)
                .for_each(|()| async {}),
        );
        answers_done.send(()).ok();
    })?;
    let (mover, gone) = (events.clone(), end.clone());
    thread("serve-events", move || {
        if mover.run_blocking() {
            gone.send(End::Backend).ok();
        }
    })?;
    let (reader, pump) = (shared.clone(), events.clone());
    thread("serve-reader", move || {
        let mut from = Inbound::new(input);
        let result = greeted(&mut from).and_then(|()| {
            loop {
                match from.next() {
                    Ok(Some((lane, id, payload))) => {
                        reader.receive(&backend, &pump, lane, id, payload)?;
                    }
                    Ok(None) => return Ok(()),
                    Err(error) => return Err(error.to_string()),
                }
            }
        });
        // A host call would wait for an answer that cannot come.
        reader.drop_hosts();
        end.send(End::Connection(result)).ok();
    })?;

    Ok(Served {
        shared,
        events,
        ended,
        answered,
        written,
    })
}
