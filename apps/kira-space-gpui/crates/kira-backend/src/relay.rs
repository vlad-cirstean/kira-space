//! One [`Backend`] for the app's whole life over processes that may die: when the backend ends
//! without being asked to, the relay starts another and the app keeps its handle. Calls in flight
//! fail as they would without the relay, and nothing is sent twice.

use kira_base::sync::unpoisoned;
use std::collections::{BTreeSet, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use arc_swap::ArcSwap;
use kira_wire::hostcall::{CloseAnswer, OsEvent, WindowEvent, WindowState};
use kira_wire::{Channel, Json};

use crate::backend::{Backend, BackendGone, Call, CallError, Stream};
use crate::host::HostCalls;
use crate::message::{Event, Events, StreamName};
use crate::pump::Pump;
use crate::sidecar::StartError;

/// On [`Backend::events`], between the last event of the backend that died and the first of the
/// one that replaced it: everything the app holds of the old one is stale.
pub const RESTARTED: Channel<()> = Channel::new("shell:backendRestarted");

/// The Rust backend emits it once the data program was replaced and what the old one left was
/// settled: what the app holds of that program is stale, the rest of the backend is as it was.
pub const DATA_RESTARTED: Channel<()> = Channel::new("data:restarted");

/// The Rust backend emits it when the data program is gone for good. The backend goes on.
pub const DATA_LOST: Channel<()> = Channel::new("data:lost");

/// A window was reported open again to a restarted backend, which therefore knows it. The payload
/// is its key.
pub const REOPENED: Channel<String> = Channel::new("shell:windowReopened");

/// A quit was asked for while no backend was there, and follows [`RESTARTED`]. It is not passed
/// on: a new backend knows of nothing unsaved until the app has told it, then the app quits.
pub const QUIT_HELD: Channel<()> = Channel::new("shell:quitHeld");

/// This many crashes inside [`Policy::window`] end the relay.
const CRASHES: usize = 3;

/// When to try again, and when to give up.
#[derive(Clone, Copy, Debug)]
pub struct Policy {
    /// The wait before each start. All failing ends the relay.
    pub delays: [Duration; 3],
    /// How long a crash counts.
    pub window: Duration,
}

impl Default for Policy {
    fn default() -> Self {
        Self {
            delays: [
                Duration::from_millis(250),
                Duration::from_secs(1),
                Duration::from_secs(4),
            ],
            window: Duration::from_secs(60),
        }
    }
}

/// What the shell says unasked, in order.
enum Report {
    Window(WindowState),
    Os(OsEvent),
}

#[derive(Default)]
struct State {
    /// Set from the moment the backend is seen gone to the swap: what the next one must still hear.
    held: Option<Vec<Report>>,
    quit: bool,
    stopping: bool,
    restarted: bool,
    host: Option<Arc<dyn HostCalls>>,
    /// What the app last said about its windows, which a new backend does not know.
    focused: Option<String>,
    hidden: BTreeSet<String>,
}

impl State {
    fn note(&mut self, report: &WindowState) {
        let key = report.key.as_str();
        let event = &report.event;
        if *event == WindowEvent::FOCUSED {
            self.focused = Some(key.to_owned());
        } else if *event == WindowEvent::HIDDEN {
            self.hidden.insert(key.to_owned());
        } else if *event == WindowEvent::SHOWN || *event == WindowEvent::CLOSED {
            self.hidden.remove(key);
        }
        if (*event == WindowEvent::BLURRED
            || *event == WindowEvent::HIDDEN
            || *event == WindowEvent::CLOSED)
            && self.focused.as_deref() == Some(key)
        {
            self.focused = None;
        }
    }

    /// What follows the `opened` report of `key` so the backend knows the window as it is.
    fn known(&self, key: &str) -> impl Iterator<Item = WindowState> + use<> {
        let report = |event| WindowState {
            event,
            key: key.to_owned(),
            ..WindowState::default()
        };
        let hidden = self
            .hidden
            .contains(key)
            .then(|| report(WindowEvent::HIDDEN));
        let focused = (self.focused.as_deref() == Some(key)).then(|| report(WindowEvent::FOCUSED));
        hidden.into_iter().chain(focused)
    }
}

/// The backend in use and what copies its events onto the app's one channel.
struct Live {
    backend: Arc<dyn Backend>,
    pump: Pump,
}

impl Live {
    fn new(backend: Arc<dyn Backend>, events: &async_channel::Sender<Event>) -> Self {
        let pump = Pump::new(backend.events(), events.clone());
        Self { backend, pump }
    }
}

struct Shared {
    inner: ArcSwap<Live>,
    events: async_channel::Sender<Event>,
    state: Mutex<State>,
    /// Set once the relay gave up.
    failed: OnceLock<BackendGone>,
    /// Set by the owner when the backend asked to exit.
    exiting: Arc<AtomicBool>,
}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        unpoisoned(self.state.lock())
    }

    /// Whether the backend that just ended was meant to.
    fn expected(&self) -> bool {
        self.exiting.load(Ordering::SeqCst) || self.state().stopping
    }

    fn event(&self, channel: &str, payload: Json) {
        // It fails only when the app dropped its receivers.
        self.events
            .try_send(Event {
                channel: channel.into(),
                window: None,
                focused: false,
                payload,
            })
            .ok();
    }

    fn forward(&self, state: &State, report: Report) {
        let live = self.inner.load();
        let inner = &live.backend;
        let report = match report {
            Report::Window(report) => report,
            Report::Os(event) => return inner.report_os(event),
        };
        if report.event != WindowEvent::OPENED {
            inner.report_window(report);
            return;
        }
        if state.restarted {
            self.event(REOPENED.name(), Json::String(report.key.clone()));
        }
        let after = state.known(&report.key);
        inner.report_window(report);
        for report in after {
            inner.report_window(report);
        }
    }

    /// Passes `report` on, or keeps it for the next backend while there is none.
    fn say(&self, state: &mut State, report: Report) {
        if state.held.is_none() && self.inner.load().backend.is_gone() {
            state.held = Some(Vec::new());
        }
        match &mut state.held {
            Some(held) => held.push(report),
            None => self.forward(state, report),
        }
    }

    /// Puts `next` in place of the dead backend. `false` when the app shut down meanwhile.
    fn swap(&self, next: Arc<dyn Backend>) -> bool {
        let mut state = self.state();
        if state.stopping {
            drop(state);
            next.shutdown();
            return false;
        }
        if let Some(host) = &state.host {
            next.serve_host(host.clone());
        }
        let live = Arc::new(Live::new(next, &self.events));
        // A call on the new backend must not move its events ahead of the notice.
        let held = live.pump.hold();
        self.inner.store(live.clone());
        state.restarted = true;
        self.event(RESTARTED.name(), Json::Null);
        drop(held);
        for report in state.held.take().unwrap_or_default() {
            self.forward(&state, report);
        }
        if std::mem::take(&mut state.quit) {
            self.event(QUIT_HELD.name(), Json::Null);
        }
        true
    }
}

/// Why `backend`, whose events closed, is gone.
fn why(backend: &dyn Backend) -> BackendGone {
    let ask = backend.call_raw("AppService.Info", Json::Array(Vec::new()));
    match ask.wait_blocking() {
        Err(CallError::BackendGone(gone)) => gone,
        _ => BackendGone {
            reason: "the event stream closed".into(),
            stderr: String::new(),
        },
    }
}

/// The next backend, or why there is none. `None` when the app ends meanwhile.
fn restart(
    shared: &Shared,
    policy: &Policy,
    start: &mut impl FnMut() -> Result<Arc<dyn Backend>, StartError>,
    mut gone: BackendGone,
) -> Option<Result<Arc<dyn Backend>, BackendGone>> {
    for delay in policy.delays {
        std::thread::sleep(delay);
        if shared.expected() {
            return None;
        }
        let error = match start() {
            Ok(next) => return Some(Ok(next)),
            Err(error) => error,
        };
        // Another build of the backend stays another build.
        let last = matches!(error, StartError::Mismatch { .. });
        gone = match error {
            StartError::Failed(gone) => gone,
            error => BackendGone {
                reason: error.to_string(),
                stderr: String::new(),
            },
        };
        if last {
            break;
        }
    }
    Some(Err(gone))
}

/// Runs each backend's event pump, and replaces a backend that died.
fn run(
    shared: &Shared,
    policy: Policy,
    mut start: impl FnMut() -> Result<Arc<dyn Backend>, StartError>,
) {
    let mut crashes = VecDeque::new();
    loop {
        let live = shared.inner.load_full();
        if !live.pump.run_blocking() {
            return;
        }
        if shared.expected() {
            return;
        }
        shared.state().held.get_or_insert_default();
        let gone = why(live.backend.as_ref());
        // Reaps it: the next one needs the home's lock.
        live.backend.shutdown();
        let now = Instant::now();
        crashes.retain(|at| now.duration_since(*at) < policy.window);
        crashes.push_back(now);
        let next = if crashes.len() >= CRASHES {
            Err(gone)
        } else {
            match restart(shared, &policy, &mut start, gone) {
                Some(next) => next,
                None => return,
            }
        };
        match next {
            Ok(next) => {
                if !shared.swap(next) {
                    return;
                }
            }
            Err(gone) => {
                // Only this thread sets it.
                shared.failed.set(gone).ok();
                shared.state().held = None;
                return;
            }
        }
    }
}

/// See the module. Its [`Backend::events`] close only when the app ends the backend or the relay
/// gives up.
pub struct Relay {
    shared: Arc<Shared>,
    events: Events,
}

impl Relay {
    /// Relays `first`; `start` makes each replacement, with its host calls served. `exiting` is set
    /// by the caller once the backend asked to exit, so its end is not read as a crash.
    pub fn new(
        first: Arc<dyn Backend>,
        exiting: Arc<AtomicBool>,
        policy: Policy,
        start: impl FnMut() -> Result<Arc<dyn Backend>, StartError> + Send + 'static,
    ) -> Result<Self, StartError> {
        let (tx, events) = async_channel::unbounded();
        let shared = Arc::new(Shared {
            inner: ArcSwap::from_pointee(Live::new(first, &tx)),
            events: tx,
            state: Mutex::default(),
            failed: OnceLock::new(),
            exiting,
        });
        let relay = shared.clone();
        std::thread::Builder::new()
            .name("backend-relay".into())
            .spawn(move || {
                run(&relay, policy, start);
                relay.events.close();
            })
            .map_err(StartError::Spawn)?;
        Ok(Self { shared, events })
    }

    fn failed(&self) -> Option<CallError> {
        self.shared
            .failed
            .get()
            .map(|gone| CallError::BackendGone(gone.clone()))
    }
}

impl Backend for Relay {
    fn call_raw(&self, method: &str, args: Json) -> Call<Json> {
        match self.failed() {
            Some(error) => Call::ready(Err(error)),
            None => {
                let live = self.shared.inner.load();
                live.backend.call_raw(method, args).after(live.pump.clone())
            }
        }
    }

    fn events(&self) -> Events {
        self.events.clone()
    }

    fn open_stream(&self, name: StreamName) -> Result<Stream, CallError> {
        match self.failed() {
            Some(error) => Err(error),
            None => self.shared.inner.load().backend.open_stream(name),
        }
    }

    fn serve_host(&self, calls: Arc<dyn HostCalls>) {
        // Kept for the backends to come; the old server drops outside the lock.
        let previous = self.shared.state().host.replace(calls.clone());
        drop(previous);
        self.shared.inner.load().backend.serve_host(calls);
    }

    fn report_window(&self, report: WindowState) {
        let mut state = self.shared.state();
        // No backend will ever hear it.
        if self.shared.failed.get().is_some() {
            return;
        }
        state.note(&report);
        self.shared.say(&mut state, Report::Window(report));
    }

    fn report_os(&self, event: OsEvent) {
        let mut state = self.shared.state();
        if self.shared.failed.get().is_none() {
            self.shared.say(&mut state, Report::Os(event));
        }
    }

    fn request_close(&self, key: &str) -> Call<CloseAnswer> {
        match self.failed() {
            Some(error) => Call::ready(Err(error)),
            None => {
                let live = self.shared.inner.load();
                live.backend.request_close(key).after(live.pump.clone())
            }
        }
    }

    fn is_gone(&self) -> bool {
        self.failed().is_some() || self.shared.inner.load().backend.is_gone()
    }

    fn quit(&self) {
        let mut state = self.shared.state();
        if state.held.is_some() || self.shared.inner.load().backend.is_gone() {
            state.quit = true;
        } else {
            self.shared.inner.load().backend.quit();
        }
    }

    fn shutdown(&self) {
        self.shared.state().stopping = true;
        self.shared.inner.load_full().backend.shutdown();
    }

    fn shutdown_within(&self, grace: Duration) {
        self.shared.state().stopping = true;
        self.shared.inner.load_full().backend.shutdown_within(grace);
    }
}

impl Drop for Relay {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[cfg(test)]
mod tests;
