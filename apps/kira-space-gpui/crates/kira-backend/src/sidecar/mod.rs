//! The [`Backend`] over a child process: one writer and one reader thread.

mod process;
#[cfg(test)]
mod served;
#[cfg(test)]
mod tests;

use kira_base::sync::unpoisoned;
use std::collections::HashMap;
use std::ffi::OsString;
use std::fmt;
use std::io::{self, Read, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, mpsc};
use std::time::Duration;

use kira_wire::hostcall::{CloseAnswer, OsEvent, WindowEvent, WindowState};
use kira_wire::{Json, SCHEMA_HASH};

use self::process::{Process, Tail, wait_exit};
use crate::backend::{
    Backend, BackendGone, Call, CallError, MAX_JSON_MESSAGE, Replier, Reply, Stream, StreamError,
    StreamSink, lane_limit, result_limit, stream_lane,
};
use crate::frame::{Lane, PROTOCOL};
use crate::host::{self, DoorCalls, HostCalls, HostCancel, codes, is_door_call, wire_error};
use crate::inbound::Inbound;
use crate::message::{Control, Event, Events, RESULT_PREFIX, StreamName, WireError};
use crate::outbound::{Key, Outbound};

/// How long a child that broke the protocol has to leave before it is killed.
const BROKEN_GRACE: Duration = Duration::from_secs(2);
/// How long a sound child has to leave after its stdin closes. Above the sum of the Go teardown's
/// own bounds: killing it earlier orphans its scripts and loses what it had not written.
const SHUTDOWN_GRACE: Duration = Duration::from_secs(30);
/// How long the last output of a dead child is waited for.
const DRAIN: Duration = Duration::from_millis(500);
/// Stdout closing reports the usual exit at once; this finds the rest.
const EXIT_POLL: Duration = Duration::from_secs(1);

/// What to start and how to greet it.
pub struct StartOptions {
    pub program: PathBuf,
    pub args: Vec<OsString>,
    /// Added to this process's environment.
    pub envs: Vec<(OsString, OsString)>,
    pub app_version: String,
    pub handshake_timeout: Duration,
    /// How long `shutdown` waits for the backend's teardown before killing it.
    pub shutdown_grace: Duration,
    /// Serves host calls from the first one. The backend can make one before `start` returns.
    pub host: Option<Arc<dyn HostCalls>>,
    /// Answers the host calls between the backend's two halves; see [`DoorCalls`].
    pub doors: Option<Arc<dyn DoorCalls>>,
}

impl StartOptions {
    pub fn new(program: impl Into<PathBuf>, app_version: impl Into<String>) -> Self {
        Self {
            program: program.into(),
            args: Vec::new(),
            envs: Vec::new(),
            app_version: app_version.into(),
            handshake_timeout: Duration::from_secs(30),
            shutdown_grace: SHUTDOWN_GRACE,
            host: None,
            doors: None,
        }
    }
}

#[derive(Debug)]
pub enum StartError {
    Spawn(io::Error),
    /// The backend ended or broke the protocol before its hello.
    Failed(BackendGone),
    /// The backend speaks another protocol or wire schema.
    Mismatch {
        protocol: u32,
        schema: String,
        stderr: String,
    },
    Timeout {
        stderr: String,
    },
}

impl fmt::Display for StartError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Spawn(error) => write!(f, "start the backend: {error}"),
            Self::Failed(gone) => write!(f, "the backend did not start: {gone}"),
            Self::Mismatch {
                protocol, schema, ..
            } => write!(
                f,
                "the backend speaks protocol {protocol} with schema {schema}, \
                 this app protocol {PROTOCOL} with schema {SCHEMA_HASH}"
            ),
            Self::Timeout { stderr } => write!(f, "the backend sent no hello\n{stderr}"),
        }
    }
}

impl std::error::Error for StartError {}

/// Starts the Go backend and returns once both sides have said hello.
pub fn start(options: StartOptions) -> Result<Arc<dyn Backend>, StartError> {
    let mut child = Command::new(&options.program)
        .args(&options.args)
        .envs(options.envs.iter().map(|(key, value)| (key, value)))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(StartError::Spawn)?;
    let (Some(stdin), Some(stdout), Some(stderr)) =
        (child.stdin.take(), child.stdout.take(), child.stderr.take())
    else {
        Process::kill(&mut child);
        return Err(StartError::Spawn(io::Error::other("child pipes missing")));
    };
    Ok(Arc::new(connect(
        stdout,
        stdin,
        stderr,
        Box::new(child),
        options,
    )?))
}

struct HostRunning {
    /// Ends the call's wait, or a door call's handler.
    cancel: HostCancel,
    door: bool,
}

#[derive(Default)]
struct State {
    /// Calls and close requests waiting for an answer.
    pending: HashMap<u64, Replier>,
    /// The result limit of calls that may pass the lane's; kept past a cancel, as the result may
    /// still come.
    large: HashMap<u64, usize>,
    streams: HashMap<u64, (Lane, async_channel::Sender<Vec<u8>>)>,
    events: Option<async_channel::Sender<Event>>,
    host: Option<Arc<dyn HostCalls>>,
    doors: Option<Arc<dyn DoorCalls>>,
    /// Host calls whose answer is still wanted.
    host_running: HashMap<u64, HostRunning>,
    gone: Option<BackendGone>,
}

struct Shared {
    outbound: Outbound,
    state: Mutex<State>,
    process: Mutex<Box<dyn Process>>,
    stderr: Tail,
    shutdown_grace: Duration,
    /// One sequence for calls, streams and window reports: they share the control lane.
    ids: AtomicU64,
}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        unpoisoned(self.state.lock())
    }

    fn id(&self) -> u64 {
        self.ids.fetch_add(1, Ordering::Relaxed)
    }

    /// Sends a control message nothing answers.
    fn tell(&self, message: &Control) {
        let id = self.id();
        self.control(Key::Call(id), Lane::Control, id, message);
    }

    /// Queues a control message; `false` when it is over the limit or cannot be written as JSON.
    fn control(&self, key: Key, lane: Lane, id: u64, message: &Control) -> bool {
        match serde_json::to_vec(message) {
            Ok(payload) if payload.len() <= MAX_JSON_MESSAGE => {
                self.outbound.json(key, lane, id, payload);
                true
            }
            _ => false,
        }
    }

    /// Registers a waiter under a new id and sends what `message` builds.
    fn request<R>(
        self: &Arc<Self>,
        message: &Control,
        cancel: impl FnOnce(&Shared, u64) + Send + Sync + 'static,
    ) -> Call<R> {
        let id = self.id();
        let call = {
            let mut state = self.state();
            if let Some(gone) = &state.gone {
                return Call::ready(Err(CallError::BackendGone(gone.clone())));
            }
            let shared = self.clone();
            let (replier, call) = Call::pair(move || {
                if shared.state().pending.remove(&id).is_some() {
                    cancel(&shared, id);
                }
            });
            state.pending.insert(id, replier);
            if let Control::Call { method, .. } = message {
                let limit = result_limit(method);
                if limit > MAX_JSON_MESSAGE {
                    state.large.insert(id, limit);
                }
            }
            call
        };
        if !self.control(Key::Call(id), Lane::Control, id, message) {
            self.state().pending.remove(&id);
            return Call::ready(Err(CallError::TooLarge));
        }
        call
    }

    /// Ends the connection once: everything waiting fails and every receiver closes. `drain` is
    /// how long the last of stderr is waited for.
    fn fail(&self, reason: String, drain: Duration) {
        if self.state().gone.is_some() {
            return;
        }
        let stderr = self.stderr.text(drain);
        let gone = BackendGone { reason, stderr };
        // The host and door servers go too: they may hold this backend.
        let (pending, streams, events, server, doors, host_running) = {
            let mut state = self.state();
            if state.gone.is_some() {
                return;
            }
            state.gone = Some(gone.clone());
            (
                std::mem::take(&mut state.pending),
                std::mem::take(&mut state.streams),
                state.events.take(),
                state.host.take(),
                state.doors.take(),
                std::mem::take(&mut state.host_running),
            )
        };
        host_running.values().for_each(|call| call.cancel.cancel());
        self.outbound.close();
        for reply in pending.into_values() {
            // A dropped call no longer listens.
            reply.send(Err(CallError::BackendGone(gone.clone())));
        }
        drop((streams, events, server, doors));
    }

    fn kill(&self) {
        unpoisoned(self.process.lock()).kill();
    }

    fn result_limit(&self, lane: Lane, id: u64) -> usize {
        match lane {
            Lane::Control => self.state().large.get(&id).copied().unwrap_or(0),
            _ => 0,
        }
    }

    fn settle(&self, id: u64, reply: Reply) {
        if let Some(waiter) = self.state().pending.remove(&id) {
            waiter.send(reply);
        }
    }

    fn close_stream(&self, id: u64) {
        self.state().streams.remove(&id);
    }

    /// Acts on one message; `Err` is a protocol breach that ends the connection.
    fn receive(self: &Arc<Self>, lane: Lane, id: u64, payload: Vec<u8>) -> Result<(), String> {
        let bad = |error: serde_json::Error| format!("bad {lane:?} message: {error}");
        if lane == Lane::Control {
            self.state().large.remove(&id);
        }
        match lane {
            // Not parsed here: a big result would hold up every frame behind it.
            Lane::Control if is_result(&payload) => self.settle(id, Ok(result_value(payload))),
            Lane::Control => match serde_json::from_slice(&payload).map_err(bad)? {
                Control::Error { error } => {
                    self.close_stream(id);
                    self.settle(id, Err(CallError::Remote(error)));
                }
                Control::Close { .. } => self.close_stream(id),
                other => return Err(format!("unexpected control message {other:?}")),
            },
            Lane::Event => {
                let event: Event = serde_json::from_slice(&payload).map_err(bad)?;
                if let Some(events) = &self.state().events {
                    // Unbounded: it fails only when the app dropped its receivers.
                    events.try_send(event).ok();
                }
            }
            Lane::Host => match serde_json::from_slice(&payload).map_err(bad)? {
                Control::Call { method, args } => self.host_call(id, method, args),
                Control::Cancel => self.host_cancel(id),
                other => return Err(format!("unexpected host message {other:?}")),
            },
            Lane::Engine | Lane::GitGraph => {
                // No byte limit: the engine plane answers requests and the graph plane sends
                // against credit, so what is queued here is bounded by what this side asked for.
                if let Some((kind, inbox)) = self.state().streams.get(&id)
                    && *kind == lane
                {
                    inbox.try_send(payload).ok();
                }
            }
        }
        Ok(())
    }

    /// A door call stays wanted: its answer may hold what the work got before it ended.
    fn host_cancel(&self, id: u64) {
        let mut state = self.state();
        let Some(call) = state.host_running.get(&id) else {
            return;
        };
        call.cancel.cancel();
        if !call.door {
            state.host_running.remove(&id);
        }
    }

    /// Runs a host call off the reader thread.
    fn host_call(self: &Arc<Self>, id: u64, method: String, args: Json) {
        let cancel = HostCancel::default();
        let door = is_door_call(&method);
        let (server, doors) = {
            let mut state = self.state();
            let running = HostRunning {
                cancel: cancel.clone(),
                door,
            };
            state.host_running.insert(id, running);
            (state.host.clone(), state.doors.clone())
        };
        let server = server.map(|server| server.cancellable(&cancel).unwrap_or(server));
        let served = if door {
            doors.is_some()
        } else {
            server.is_some()
        };
        let answer = move |method: &str, args| {
            if door {
                host::answer_door(doors.as_deref(), method, args, &cancel)
            } else {
                host::answer(server.as_deref(), method, args)
            }
        };
        if !served {
            self.host_answer(id, answer(&method, args));
            return;
        }
        let shared = self.clone();
        let spawned = std::thread::Builder::new()
            .name("host-call".into())
            .spawn(move || shared.host_answer(id, answer(&method, args)));
        if let Err(error) = spawned {
            self.host_answer(id, Err(wire_error(codes::INTERNAL, error.to_string())));
        }
    }

    fn host_answer(&self, id: u64, answer: Result<Json, WireError>) {
        if self.state().host_running.remove(&id).is_none() {
            return;
        }
        let message = match answer {
            Ok(value) => Control::Result { value },
            Err(error) => Control::Error { error },
        };
        if !self.control(Key::Host(id), Lane::Host, id, &message) {
            let error = wire_error(codes::TOO_LARGE, "host call result too large");
            self.control(Key::Host(id), Lane::Host, id, &Control::Error { error });
        }
    }
}

fn is_result(payload: &[u8]) -> bool {
    payload.starts_with(RESULT_PREFIX) && payload.ends_with(b"}")
}

fn result_value(mut payload: Vec<u8>) -> Vec<u8> {
    payload.pop();
    payload.drain(..RESULT_PREFIX.len());
    payload
}

struct Sidecar {
    shared: Arc<Shared>,
    events: Events,
}

struct SidecarStream {
    shared: Arc<Shared>,
    lane: Lane,
    name: StreamName,
    id: u64,
}

impl StreamSink for SidecarStream {
    fn send(&self, message: Vec<u8>) -> Result<(), StreamError> {
        if message.len() > lane_limit(self.lane) {
            return Err(StreamError::TooLarge);
        }
        if !self.shared.state().streams.contains_key(&self.id) {
            return Err(StreamError::Closed);
        }
        self.shared.outbound.stream(self.lane, self.id, message)
    }

    fn close(&self) {
        if self.shared.state().streams.remove(&self.id).is_none() {
            return;
        }
        let close = Control::Close { stream: self.name };
        if let Ok(payload) = serde_json::to_vec(&close) {
            self.shared.outbound.close_stream(self.id, payload);
        }
    }
}

impl Backend for Sidecar {
    fn call_raw(&self, method: &str, args: Json) -> Call<Json> {
        let message = Control::Call {
            method: method.to_owned(),
            args,
        };
        self.shared.request(&message, |shared, id| {
            if let Ok(payload) = serde_json::to_vec(&Control::Cancel) {
                shared
                    .outbound
                    .cancel(Key::Call(id), Lane::Control, id, payload);
            }
        })
    }

    fn events(&self) -> Events {
        self.events.clone()
    }

    fn open_stream(&self, name: StreamName) -> Result<Stream, CallError> {
        let lane = stream_lane(name);
        let id = self.shared.id();
        let sink = SidecarStream {
            shared: self.shared.clone(),
            lane,
            name,
            id,
        };
        let (inbox, stream) = Stream::pair(sink);
        {
            let mut state = self.shared.state();
            if let Some(gone) = &state.gone {
                let gone = gone.clone();
                // Dropping the stream closes its sink, which locks the state again.
                drop(state);
                return Err(CallError::BackendGone(gone));
            }
            state.streams.insert(id, (lane, inbox));
        }
        self.shared.control(
            Key::Stream(id),
            Lane::Control,
            id,
            &Control::Open { stream: name },
        );
        Ok(stream)
    }

    fn serve_host(&self, calls: Arc<dyn HostCalls>) {
        let previous = {
            let mut state = self.shared.state();
            // A host kept now would never be taken back, and may hold this backend.
            if state.gone.is_some() {
                return;
            }
            state.host.replace(calls)
        };
        // Outside the lock: dropping the last handle on this backend locks it again.
        drop(previous);
    }

    fn report_window(&self, state: WindowState) {
        self.shared.tell(&Control::Window(state));
    }

    fn report_os(&self, event: OsEvent) {
        self.shared.tell(&Control::Os(event));
    }

    fn request_close(&self, key: &str) -> Call<CloseAnswer> {
        let report = Control::Window(WindowState {
            event: WindowEvent::CLOSING,
            key: key.to_owned(),
            ..WindowState::default()
        });
        // A close request has no cancel: the backend finishes the handshake either way.
        self.shared.request(&report, |_, _| {})
    }

    fn is_gone(&self) -> bool {
        if self.shared.state().gone.is_some() {
            return true;
        }
        // A dead child is known here well before its events close.
        wait_exit(&self.shared.process, Duration::ZERO).is_some()
    }

    fn quit(&self) {
        self.shared.tell(&Control::Quit);
    }

    fn shutdown(&self) {
        self.shutdown_within(self.shared.shutdown_grace);
    }

    fn shutdown_within(&self, grace: Duration) {
        // Closing the queues ends the writer, which closes the child's stdin.
        self.shared
            .fail("the backend was shut down".into(), Duration::ZERO);
        let grace = grace.min(self.shared.shutdown_grace);
        if wait_exit(&self.shared.process, grace).is_none() {
            self.shared.kill();
        }
    }
}

impl Drop for Sidecar {
    fn drop(&mut self) {
        self.shutdown();
    }
}

enum Greeting {
    Hello { protocol: u32, schema: String },
    Failed(String),
}

fn greet<R: Read>(from: &mut Inbound<R>) -> Greeting {
    let message = match from.next() {
        Ok(Some((Lane::Control, _, payload))) => serde_json::from_slice(&payload),
        Ok(Some(_)) => return Greeting::Failed("the first message was no hello".into()),
        Ok(None) => return Greeting::Failed("the backend closed its output".into()),
        Err(error) => return Greeting::Failed(error.to_string()),
    };
    match message {
        Ok(Control::Hello {
            protocol, schema, ..
        }) => Greeting::Hello { protocol, schema },
        _ => Greeting::Failed("the first message was no hello".into()),
    }
}

fn read_loop<R: Read>(shared: &Arc<Shared>, mut from: Inbound<R>) {
    let (reason, grace) = loop {
        match from.next_within(|lane, id| shared.result_limit(lane, id)) {
            Ok(Some((lane, id, payload))) => {
                if let Err(reason) = shared.receive(lane, id, payload) {
                    break (reason, BROKEN_GRACE);
                }
            }
            // Its output closed cleanly: it may still be tearing down.
            Ok(None) => {
                let reason = match wait_exit(&shared.process, DRAIN) {
                    Some(status) => format!("the backend ended: {status}"),
                    None => "the backend closed its output".into(),
                };
                break (reason, shared.shutdown_grace);
            }
            Err(error) => break (error.to_string(), BROKEN_GRACE),
        }
    };
    shared.fail(reason, DRAIN);
    // A backend that still runs would wait on us for ever.
    if wait_exit(&shared.process, grace).is_none() {
        shared.kill();
    }
}

/// A grandchild can keep stdout open after the backend died; its exit still fails what waits.
fn watch_exit(shared: &Shared) {
    while shared.state().gone.is_none() {
        std::thread::sleep(EXIT_POLL);
        if let Some(status) = wait_exit(&shared.process, Duration::ZERO) {
            // Lets the reader deliver what the child wrote last.
            std::thread::sleep(DRAIN);
            shared.fail(format!("the backend ended: {status}"), DRAIN);
        }
    }
}

fn write_loop(shared: &Shared, to: impl Write) {
    if let Err(error) = shared.outbound.write_to(to) {
        // Closed first, so this is a no-op after a shutdown.
        shared.fail(format!("write to the backend: {error}"), DRAIN);
    }
}

fn thread(name: &str, run: impl FnOnce() + Send + 'static) -> Result<(), StartError> {
    std::thread::Builder::new()
        .name(name.into())
        .spawn(run)
        .map(drop)
        .map_err(StartError::Spawn)
}

/// Runs the protocol over any pipes; `start` gives it a child's.
fn connect(
    from: impl Read + Send + 'static,
    to: impl Write + Send + 'static,
    stderr: impl Read + Send + 'static,
    process: Box<dyn Process>,
    options: StartOptions,
) -> Result<Sidecar, StartError> {
    let (events_tx, events) = async_channel::unbounded();
    let shared = Arc::new(Shared {
        outbound: Outbound::default(),
        state: Mutex::new(State {
            events: Some(events_tx),
            host: options.host,
            doors: options.doors,
            ..State::default()
        }),
        process: Mutex::new(process),
        stderr: Tail::default(),
        shutdown_grace: options.shutdown_grace,
        ids: AtomicU64::new(1),
    });
    // From here on a return drops `sidecar`, which shuts the child down.
    let sidecar = Sidecar {
        shared: shared.clone(),
        events,
    };

    let collector = shared.clone();
    thread("backend-stderr", move || collector.stderr.collect(stderr))?;
    let writer = shared.clone();
    thread("backend-writer", move || write_loop(&writer, to))?;
    let hello = Control::Hello {
        protocol: PROTOCOL,
        schema: SCHEMA_HASH.into(),
        app: options.app_version,
    };
    shared.control(Key::Call(0), Lane::Control, 0, &hello);

    let (greeted, greeting) = mpsc::sync_channel(1);
    let reader = shared.clone();
    thread("backend-reader", move || {
        let mut from = Inbound::new(from);
        let greeting = greet(&mut from);
        let matches = matches!(
            &greeting,
            Greeting::Hello { protocol, schema }
                if *protocol == PROTOCOL && schema == SCHEMA_HASH
        );
        // `start` waits unless it timed out.
        greeted.send(greeting).ok();
        if matches {
            read_loop(&reader, from);
        }
    })?;

    match greeting.recv_timeout(options.handshake_timeout) {
        Ok(Greeting::Hello { protocol, schema }) => {
            if protocol != PROTOCOL || schema != SCHEMA_HASH {
                shared.kill();
                return Err(StartError::Mismatch {
                    protocol,
                    schema,
                    stderr: shared.stderr.text(DRAIN),
                });
            }
        }
        Ok(Greeting::Failed(reason)) => {
            let status = wait_exit(&shared.process, DRAIN);
            shared.kill();
            return Err(StartError::Failed(BackendGone {
                reason: match status {
                    Some(status) => format!("{reason} ({status})"),
                    None => reason,
                },
                stderr: shared.stderr.text(DRAIN),
            }));
        }
        Err(_) => {
            shared.kill();
            return Err(StartError::Timeout {
                stderr: shared.stderr.text(DRAIN),
            });
        }
    }

    let watcher = shared.clone();
    thread("backend-exit", move || watch_exit(&watcher))?;
    Ok(sidecar)
}
