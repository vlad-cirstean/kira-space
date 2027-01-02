//! The [`Backend`] made of Rust services, with the Go program behind it for what is not ported.

use kira_base::sync::unpoisoned;
use std::collections::HashMap;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Duration;

use kira_backend::message::{Events, StreamName, WireError};
use kira_backend::{
    Backend, BackendGone, Call, CallError, HostCalls, Pump, Replier, Stream, guard, guard_future,
    stream_limit,
};
use kira_wire::Json;
use kira_wire::bridge::TERMINAL_SERVICE_OPEN;
use kira_wire::hostcall::{CloseAction, CloseAnswer, Empty, OsEvent, WindowState};
use tokio::runtime::Runtime;
use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;
use tokio::time::timeout_at;
use tokio_util::sync::CancellationToken;

use crate::clock::{Clock, SystemClock, deadline};
use crate::ctx::{Ctx, Shared};
use crate::door::{Answering, Doors, Loss, Notice};
use crate::error::{ServiceError, codes};
use crate::host::{Host, HostSlot};
use crate::runtime::{self, Running, Spawner};
use crate::service::{BuildError, MethodHandler, Registry, Service, StreamHandler, is_door};
use crate::shell::{QuitAnswer, Shell};
use crate::stream;
use crate::unported::{NOT_PORTED, not_ported};
use crate::upstream::Upstream;

/// How long a stop waits for cancelled calls before it goes on.
const CANCEL_GRACE: Duration = Duration::from_secs(5);
/// The whole stop: the grace a sidecar gets today.
const STOP_GRACE: Duration = Duration::from_secs(30);
/// What of the budget is kept for the data program's kill.
const REAP: Duration = Duration::from_secs(1);
/// What a step still gets once the budget is spent, so that a ready one finishes.
const LAST_GRACE: Duration = Duration::from_millis(100);

/// What a backend is made of.
pub struct Config {
    pub services: Vec<Arc<dyn Service>>,
    /// Services, by name, that the Go program serves.
    pub data: &'static [&'static str],
    /// Services answered here in part: a method nobody serves here goes to the data program.
    pub partly: &'static [&'static str],
    /// Every method of the app: one of these without a handler answers `E_NOT_PORTED`.
    pub known: &'static [&'static str],
    pub upstream: Option<Upstream>,
    pub clock: Arc<dyn Clock>,
    /// The list the backend keeps of what runs.
    pub running: Running,
    /// The budget of a stop.
    pub grace: Duration,
    /// Bound to this backend's door answerers; the Go program was started with a clone.
    pub doors: Doors,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            services: Vec::new(),
            data: &[],
            partly: &[],
            known: &[],
            upstream: None,
            clock: Arc::new(SystemClock),
            running: Running::default(),
            grace: STOP_GRACE,
            doors: Doors::default(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Phase {
    Starting,
    Ready,
    Stopping,
    /// A service did not start.
    Failed(String),
    Gone,
}

pub(crate) enum Report {
    Window(WindowState),
    Os(OsEvent),
    Close(String, Replier),
    Quit,
}

#[derive(Default)]
struct Done {
    ended: Mutex<bool>,
    changed: Condvar,
}

struct Core {
    shared: Arc<Shared>,
    methods: HashMap<&'static str, MethodHandler>,
    streams: Vec<(StreamName, StreamHandler)>,
    shell: Option<Arc<dyn Shell>>,
    data: &'static [&'static str],
    partly: &'static [&'static str],
    known: &'static [&'static str],
    upstream: Option<(Upstream, Pump)>,
    events: Events,
    answering: Arc<Answering>,
    phase: watch::Sender<Phase>,
    /// Ends every call and stream.
    calls: CancellationToken,
    /// The services that started, in order, each with the token of its own work.
    started: Mutex<Vec<(Arc<dyn Service>, CancellationToken)>>,
    stop: mpsc::UnboundedSender<bool>,
    done: Done,
    grace: Duration,
}

/// Returns at once: services start behind it, and calls wait for them.
pub fn start(config: Config) -> Result<Arc<dyn Backend>, BuildError> {
    let mut registry = Registry::new(config.data);
    for service in &config.services {
        let name = service.name();
        guard(format!("{name}.register"), || {
            registry.add(service.clone());
        })
        .map_err(|error| BuildError::Runtime(error.message))?;
    }
    if let Some(error) = registry.error.take() {
        return Err(error);
    }
    let runtime = runtime::build().map_err(|error| BuildError::Runtime(error.to_string()))?;
    let (events_tx, events) = async_channel::unbounded();
    let (notices, noticed) = mpsc::unbounded_channel();
    let program = config.upstream.as_ref().map(|upstream| upstream.0.clone());
    let lost = notices.clone();
    let upstream = config.upstream.map(|upstream| {
        let pump = upstream.pump(events_tx.clone(), notices);
        (upstream, pump)
    });
    let (stop, stop_asked) = mpsc::unbounded_channel();
    let (reports, reported) = mpsc::unbounded_channel();
    let shared = Arc::new(Shared {
        spawner: Spawner::new(runtime.handle().clone()),
        events: events_tx,
        host: HostSlot::new(None),
        closing: CancellationToken::new(),
        clock: config.clock,
        running: config.running,
        program,
        reports,
    });
    let answering = Arc::new(Answering {
        shared: shared.clone(),
        table: registry.doors,
        token: CancellationToken::new(),
    });
    let core = Arc::new(Core {
        shared,
        answering: answering.clone(),
        methods: registry.methods,
        streams: registry.streams,
        shell: registry.shell,
        data: config.data,
        partly: config.partly,
        known: config.known,
        upstream,
        events,
        phase: watch::Sender::new(Phase::Starting),
        calls: CancellationToken::new(),
        started: Mutex::default(),
        stop,
        done: Done::default(),
        grace: config.grace,
    });

    if let Some((_, pump)) = &core.upstream {
        let pump = pump.clone();
        core.shared.spawner.detached(async move {
            if pump.run().await {
                tracing::warn!(scope = "upstream", "the data program is gone");
                // After every notice it sent.
                lost.send(Notice::Lost(Loss::GaveUp)).ok();
            }
        });
    }
    let abandon = CancellationToken::new();
    let starting = core.shared.spawner.detached({
        let (core, services, abandon) = (core.clone(), config.services, abandon.clone());
        async move {
            tokio::select! {
                () = abandon.cancelled() => {}
                () = core.start_services(services) => {}
            }
        }
    });
    core.shared.spawner.detached(core.clone().hear(reported));
    config.doors.bind(&answering);
    core.shared.spawner.detached({
        let core = core.clone();
        async move {
            // A backend that does not start takes no notice.
            if core.wait_ready("door", &core.calls).await.is_ok() {
                core.answering.hear(noticed, &core.calls).await;
            }
        }
    });

    let ends = core.clone();
    std::thread::Builder::new()
        .name("backend-stop".into())
        .spawn(move || ends.run_to_end(runtime, stop_asked, abandon, starting))
        .map_err(|error| BuildError::Runtime(error.to_string()))?;
    Ok(Arc::new(RustBackend(core)))
}

fn answered<R>(reply: Result<Vec<u8>, CallError>) -> Call<R> {
    let (replier, call) = Call::pair(|| {});
    replier.send(reply);
    call
}

fn refused<R>(error: ServiceError) -> Call<R> {
    answered(Err(CallError::Remote(error.into_wire())))
}

fn gone(reason: &str) -> CallError {
    CallError::BackendGone(BackendGone {
        reason: reason.to_owned(),
        stderr: String::new(),
    })
}

fn stopping(code: &str, what: &str) -> CallError {
    CallError::Remote(
        ServiceError::new(code, format!("{what}: the backend is shutting down")).into_wire(),
    )
}

fn encoded<T: serde::Serialize>(value: &T) -> Result<Vec<u8>, CallError> {
    serde_json::to_vec(value).map_err(|error| CallError::Encode(error.to_string()))
}

impl Core {
    fn ctx(&self, token: CancellationToken) -> Ctx {
        Ctx {
            shared: self.shared.clone(),
            token,
        }
    }

    fn started(&self) -> MutexGuard<'_, Vec<(Arc<dyn Service>, CancellationToken)>> {
        unpoisoned(self.started.lock())
    }

    /// Why `what` cannot be asked for now.
    fn refusal(&self, what: &str) -> Option<CallError> {
        match &*self.phase.borrow() {
            Phase::Starting | Phase::Ready => None,
            // A refused open is a conflict. Any other caller keeps `E_CANCELLED`: a save reads a
            // conflict as a stale write.
            Phase::Stopping if what == TERMINAL_SERVICE_OPEN.name() => {
                Some(stopping(codes::CONFLICT, what))
            }
            Phase::Stopping => Some(stopping(codes::CANCELLED, what)),
            Phase::Failed(reason) => Some(gone(reason)),
            Phase::Gone => Some(gone("the backend ended")),
        }
    }

    async fn wait_ready(&self, what: &str, cancel: &CancellationToken) -> Result<(), CallError> {
        let mut phase = self.phase.subscribe();
        tokio::select! {
            biased;
            // The sender is in `self`, so the wait cannot fail.
            _ = phase.wait_for(|phase| *phase != Phase::Starting) => {}
            () = cancel.cancelled() => {}
        }
        match &*self.phase.borrow() {
            Phase::Ready => Ok(()),
            Phase::Starting => Err(CallError::Remote(
                ServiceError::new(codes::CANCELLED, format!("{what}: cancelled")).into_wire(),
            )),
            // Whoever waits here was accepted before the stop: the stop cancels it.
            Phase::Stopping => Err(stopping(codes::CANCELLED, what)),
            Phase::Failed(reason) => Err(gone(reason)),
            Phase::Gone => Err(gone("the backend ended")),
        }
    }

    async fn start_services(&self, services: Vec<Arc<dyn Service>>) {
        let root = CancellationToken::new();
        for service in services {
            let name = service.name();
            let token = root.child_token();
            // Cancels on every way out but a success: an error, a panic, an abandoned start.
            let unstarted = token.clone().drop_guard();
            let ctx = self.ctx(token);
            let starting = service.clone();
            let result = guard_future(
                format!("{name}.start"),
                async move { starting.start(ctx).await },
            )
            .await
            .unwrap_or_else(|panic| Err(ServiceError::from_wire(panic)));
            if let Err(error) = result {
                tracing::error!(
                    scope = "lifecycle",
                    service = name,
                    code = error.code.as_str(),
                    cause = error.cause().map(ToString::to_string).unwrap_or_default(),
                    "service did not start"
                );
                let reason = format!("{name} did not start: {}", error.message);
                self.phase.send_if_modified(|phase| {
                    let starting = *phase == Phase::Starting;
                    if starting {
                        *phase = Phase::Failed(reason);
                    }
                    starting
                });
                self.request_stop(false);
                return;
            }
            self.started().push((service, unstarted.disarm()));
        }
        self.phase.send_if_modified(|phase| {
            let starting = *phase == Phase::Starting;
            if starting {
                *phase = Phase::Ready;
            }
            starting
        });
    }

    /// Hands the reports to the shell, in order, once it has started.
    async fn hear(self: Arc<Self>, mut reports: mpsc::UnboundedReceiver<Report>) {
        let Some(shell) = self.shell.clone() else {
            return;
        };
        if self.wait_ready("shell", &self.calls).await.is_err() {
            return;
        }
        while let Some(report) = reports.recv().await {
            match report {
                Report::Window(state) => {
                    // A panic is one lost report.
                    if let Err(error) = guard("shell.window", || shell.window(state)) {
                        tracing::error!(
                            scope = "shell",
                            code = error.code,
                            error = %error.message,
                            "window report failed"
                        );
                    }
                }
                Report::Os(event) => {
                    if let Err(error) = guard("shell.os", || shell.os(event)) {
                        tracing::error!(
                            scope = "shell",
                            code = error.code,
                            error = %error.message,
                            "os report failed"
                        );
                    }
                }
                Report::Close(key, replier) => {
                    let closing = guard("shell.close", || shell.close(key));
                    self.shared.spawner.call(async move {
                        let answer = match closing {
                            Ok(closing) => guard_future("shell.close", closing).await,
                            Err(error) => Err(error),
                        };
                        replier.send(match answer {
                            Ok(answer) => encoded(&answer),
                            Err(error) => Err(CallError::Remote(error)),
                        });
                    });
                }
                Report::Quit => {
                    let quit = guard("shell.quit", || shell.quit());
                    let core = self.clone();
                    self.shared.spawner.call(async move {
                        let answer = match quit {
                            Ok(quit) => guard_future("shell.quit", quit).await,
                            Err(error) => Err(error),
                        };
                        // A shell that failed must not keep the app open.
                        if !matches!(answer, Ok(QuitAnswer::Held)) {
                            core.request_stop(true);
                        }
                    });
                }
            }
        }
    }

    /// Refuses new calls from now on and starts the stop. Only the first request counts.
    fn request_stop(&self, quit: bool) {
        self.phase.send_if_modified(|phase| {
            let live = matches!(phase, Phase::Starting | Phase::Ready);
            if live {
                *phase = Phase::Stopping;
            }
            live
        });
        // It fails only once the stop has run.
        self.stop.send(quit).ok();
    }

    /// The backend's last thread: it owns the runtime, so the runtime ends on a plain thread.
    fn run_to_end(
        &self,
        runtime: Runtime,
        mut asked: mpsc::UnboundedReceiver<bool>,
        abandon: CancellationToken,
        starting: JoinHandle<()>,
    ) {
        runtime.block_on(async {
            // The sender is in `self`, so it cannot close first.
            let quit = asked.recv().await.unwrap_or(false);
            self.stop_all(quit, abandon, starting).await;
        });
        runtime.shutdown_timeout(LAST_GRACE);
        self.phase.send_if_modified(|phase| {
            let failed = matches!(phase, Phase::Failed(_));
            if !failed {
                *phase = Phase::Gone;
            }
            !failed
        });
        *unpoisoned(self.done.ended.lock()) = true;
        self.done.changed.notify_all();
    }

    async fn stop_all(&self, quit: bool, abandon: CancellationToken, starting: JoinHandle<()>) {
        let end = deadline(self.grace);
        let left = || end.max(deadline(LAST_GRACE));
        let spawner = &self.shared.spawner;

        abandon.cancel();
        // A cancelled start ends at its next wait.
        if timeout_at(left(), starting).await.is_err() {
            tracing::error!(scope = "lifecycle", "a service start overran the stop");
        }
        self.calls.cancel();
        spawner.calls.close();
        let cancel_end = left().min(deadline(CANCEL_GRACE));
        if timeout_at(cancel_end, spawner.calls.wait()).await.is_err() {
            tracing::warn!(
                scope = "lifecycle",
                running = self.shared.running.names().join(", "),
                "calls still running"
            );
        }

        // Beside the services' stops, so that one that hangs takes none of their time. It is cut
        // short ahead of the budget's end: a program left behind holds the lock on the home.
        let program = self.upstream.as_ref().map(|(upstream, _)| {
            let program = upstream.0.clone();
            let budget = end.saturating_duration_since(deadline(Duration::ZERO));
            let grace = budget.saturating_sub(REAP.min(budget / 4));
            spawner.blocking(move || program.shutdown_within(grace))
        });

        let started = std::mem::take(&mut *self.started());
        for (service, token) in started.into_iter().rev() {
            let name = service.name();
            let stop = guard_future(format!("{name}.stop"), async move {
                service.stop().await;
            });
            match timeout_at(left(), stop).await {
                Ok(Ok(())) => {}
                Ok(Err(_)) => {
                    tracing::error!(scope = "lifecycle", service = name, "service stop panicked");
                }
                Err(_) => {
                    tracing::error!(scope = "lifecycle", service = name, "service stop overran");
                }
            }
            token.cancel();
        }
        if let Some(ended) = program
            && timeout_at(left(), ended).await.is_err()
        {
            tracing::error!(scope = "lifecycle", "the data program did not stop in time");
        }
        spawner.tasks.close();
        if timeout_at(left(), spawner.tasks.wait()).await.is_err() {
            tracing::warn!(
                scope = "lifecycle",
                running = self.shared.running.names().join(", "),
                "tasks still running"
            );
        }

        if quit {
            self.exit_app(left()).await;
        }
        self.answering.token.cancel();
        // The app's handle goes, with what it may hold; a late host call finds the app closing.
        self.shared.closing.cancel();
        self.shared.host.send_replace(None);
        if let Some((_, pump)) = &self.upstream {
            pump.drain();
        }
        self.shared.events.close();
    }

    /// Tells the app the quit is done. A closing app needs no telling and could not answer.
    async fn exit_app(&self, end: tokio::time::Instant) {
        if self.shared.host.borrow().is_none() {
            return;
        }
        let never = CancellationToken::new();
        let host = Host {
            slot: &self.shared.host,
            cancelled: &never,
            closing: &self.shared.closing,
        };
        let exit = host.call("app.exit", |host| host.app_exit(Empty::default()));
        match timeout_at(end, exit).await {
            Ok(Ok(_)) => {}
            Ok(Err(error)) => {
                tracing::warn!(
                    scope = "lifecycle",
                    code = error.code,
                    "tell the app to exit"
                );
            }
            Err(_) => tracing::warn!(scope = "lifecycle", "the app did not answer app.exit"),
        }
    }

    /// Runs a registered method. A cancel reaches the handler by its token; it is not dropped.
    fn run(
        self: &Arc<Self>,
        name: &'static str,
        handler: MethodHandler,
        args: Vec<Json>,
    ) -> Call<Json> {
        let token = self.calls.child_token();
        let cancel = token.clone();
        let (replier, call) = Call::pair(move || cancel.cancel());
        let core = self.clone();
        self.shared.spawner.call(async move {
            let _entry = core.shared.running.enter(name);
            if let Err(error) = core.wait_ready(name, &token).await {
                replier.send(Err(error));
                return;
            }
            let ctx = core.ctx(token);
            let result = guard_future(name, async move { handler(ctx, args).await }).await;
            replier.send(match result {
                Ok(Ok(value)) => Ok(value),
                Ok(Err(error)) => {
                    if let Some(cause) = error.cause() {
                        tracing::warn!(
                            scope = "calls",
                            method = name,
                            code = error.code.as_str(),
                            cause = cause.to_string(),
                            "call failed"
                        );
                    }
                    Err(CallError::Remote(error.into_wire()))
                }
                Err(panic) => {
                    // The panic hook logs the place; the text may hold values.
                    tracing::error!(scope = "calls", method = name, "method panicked");
                    Err(CallError::Remote(panic))
                }
            });
        });
        call
    }

    /// Passes a data call on. Once the services are up the program's own call is handed out, so
    /// its result is decoded once.
    fn relay(self: &Arc<Self>, method: &str, args: Json) -> Call<Json> {
        let Some((upstream, pump)) = &self.upstream else {
            return refused(ServiceError::new(
                codes::UNAVAILABLE,
                format!("{method}: there is no data program"),
            ));
        };
        if *self.phase.borrow() == Phase::Ready {
            return upstream.0.call_raw(method, args).after(pump.clone());
        }
        let token = self.calls.child_token();
        let cancel = token.clone();
        let (replier, call) = Call::pair(move || cancel.cancel());
        let (core, program, pump) = (self.clone(), upstream.0.clone(), pump.clone());
        let method = method.to_owned();
        self.shared.spawner.call(async move {
            if let Err(error) = core.wait_ready(&method, &token).await {
                replier.send(Err(error));
                return;
            }
            let answer = program.call_raw(&method, args).after(pump).wait();
            // Dropping the wait cancels the program's call.
            tokio::select! {
                answer = answer => {
                    replier.send(answer.and_then(|value| encoded(&value)));
                }
                () = token.cancelled() => {
                    replier.send(Err(stopping(codes::CANCELLED, &method)));
                }
            }
        });
        call
    }

    fn serve_stream(self: &Arc<Self>, name: StreamName, handler: StreamHandler) -> Stream {
        let token = self.calls.child_token();
        let (sink, served) = stream::pair(stream_limit(name), token.clone());
        let (to_app, stream) = Stream::pair(sink);
        let served = served(to_app);
        let core = self.clone();
        self.shared.spawner.call(async move {
            let what = match name {
                StreamName::Engine => "engine stream",
                StreamName::GitGraph => "git graph stream",
            };
            let _entry = core.shared.running.enter(what);
            // Not the stream's own token: one closed during the start still gets its handler,
            // which reads what was sent.
            if core.wait_ready(what, &core.calls).await.is_err() {
                return;
            }
            let ctx = core.ctx(token);
            match guard_future(what, async move { handler(ctx, served).await }).await {
                Ok(Ok(())) => {}
                Ok(Err(error)) => tracing::warn!(
                    scope = "streams",
                    stream = what,
                    code = error.code,
                    "stream failed"
                ),
                Err(_) => tracing::error!(scope = "streams", stream = what, "stream panicked"),
            }
        });
        stream
    }
}

/// Dropping it ends the backend.
struct RustBackend(Arc<Core>);

impl Backend for RustBackend {
    fn call_raw(&self, method: &str, args: Json) -> Call<Json> {
        let core = &self.0;
        if let Some(error) = core.refusal(method) {
            return answered(Err(error));
        }
        let unknown = || {
            refused(ServiceError::new(
                codes::UNKNOWN_METHOD,
                format!("unknown method {method}"),
            ))
        };
        if is_door(method) {
            return unknown();
        }
        if let Some((name, handler)) = core.methods.get_key_value(method) {
            return match args {
                Json::Array(args) => core.run(name, handler.clone(), args),
                Json::Null => core.run(name, handler.clone(), Vec::new()),
                _ => refused(ServiceError::new(
                    codes::BAD_REQUEST,
                    format!("{method}: args is not an array"),
                )),
            };
        }
        let service = method
            .split_once('.')
            .map_or(method, |(service, _)| service);
        if core.data.contains(&service) || core.partly.contains(&service) {
            return core.relay(method, args);
        }
        if core.known.contains(&method) {
            return refused(not_ported(method));
        }
        unknown()
    }

    fn events(&self) -> Events {
        self.0.events.clone()
    }

    fn open_stream(&self, name: StreamName) -> Result<Stream, CallError> {
        let core = &self.0;
        if let Some(error) = core.refusal("stream") {
            return Err(error);
        }
        let served = core.streams.iter().find(|(served, _)| *served == name);
        if let Some((_, handler)) = served {
            return Ok(core.serve_stream(name, handler.clone()));
        }
        let refuse = |code: &str, message: &str| {
            Err(CallError::Remote(WireError {
                code: code.to_owned(),
                message: message.to_owned(),
                details: None,
            }))
        };
        match (name, &core.upstream) {
            (StreamName::Engine, Some((upstream, _))) => upstream.0.open_stream(name),
            (StreamName::Engine, None) => refuse(
                codes::UNAVAILABLE,
                "engine stream: there is no data program",
            ),
            (StreamName::GitGraph, _) => refuse(NOT_PORTED, "git graph stream is not ported yet"),
        }
    }

    fn serve_host(&self, calls: Arc<dyn HostCalls>) {
        let shared = &self.0.shared;
        // Under the slot's lock, so a handle never lands after the stop released it.
        shared.host.send_modify(|slot| {
            if !shared.closing.is_cancelled() {
                *slot = Some(calls.clone());
            }
        });
        if let Some((upstream, _)) = &self.0.upstream {
            upstream.0.serve_host(calls);
        }
    }

    fn report_window(&self, state: WindowState) {
        if self.0.shell.is_some() {
            // It fails only once the backend has stopped.
            self.0.shared.reports.send(Report::Window(state)).ok();
        }
    }

    fn report_os(&self, event: OsEvent) {
        if self.0.shell.is_some() {
            self.0.shared.reports.send(Report::Os(event)).ok();
        }
    }

    fn request_close(&self, key: &str) -> Call<CloseAnswer> {
        let allow = || {
            answered(encoded(&CloseAnswer {
                action: CloseAction::CLOSE,
            }))
        };
        if self.0.shell.is_none() || self.0.refusal("close").is_some() {
            return allow();
        }
        let (replier, call) = Call::pair(|| {});
        self.0
            .shared
            .reports
            .send(Report::Close(key.to_owned(), replier))
            .ok();
        call
    }

    fn is_gone(&self) -> bool {
        !matches!(*self.0.phase.borrow(), Phase::Starting | Phase::Ready)
    }

    fn quit(&self) {
        // A start that waits on the user is given up, shell or not.
        if self.0.shell.is_some() && *self.0.phase.borrow() == Phase::Ready {
            self.0.shared.reports.send(Report::Quit).ok();
        } else {
            self.0.request_stop(true);
        }
    }

    fn shutdown(&self) {
        self.0.shared.closing.cancel();
        self.0.request_stop(false);
        let done = &self.0.done;
        let ended = unpoisoned(done.ended.lock());
        let _ended = unpoisoned(done.changed.wait_while(ended, |ended| !*ended));
    }
}

impl Drop for RustBackend {
    fn drop(&mut self) {
        self.shutdown();
    }
}
