//! `TerminalService`: a window's calls on its terminals, and what runs when a window or the app
//! closes.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use futures_util::future::BoxFuture;
use kira_base::clock::deadline;
use kira_files::Service as Files;
use kira_messages::messages::catalog::backend::{
    CORE_DOCKER_EDIT_TERMINAL_WINDOW_CLOSING_BODY, CORE_TERMINAL_COMMAND_TOO_LONG_BODY,
    CORE_TERMINAL_CWD_MISSING_BODY,
};
use kira_process::locate::is_executable;
use kira_process::roots::{self, Roots};
use kira_process::run::{Env, own_env};
use kira_service::{Ctx, Emitter, Registry as Methods, Service, ServiceError, codes};
use kira_wire::bridge::{
    AgentSessionWire, AgentSessionsEvent, TERMINAL_SERVICE_ADOPT, TERMINAL_SERVICE_AGENT_SESSIONS,
    TERMINAL_SERVICE_CLAIM, TERMINAL_SERVICE_CLOSE, TERMINAL_SERVICE_DEFAULT_CWD,
    TERMINAL_SERVICE_HOLD, TERMINAL_SERVICE_OPEN, TERMINAL_SERVICE_RELEASE,
    TERMINAL_SERVICE_RESIZE, TERMINAL_SERVICE_WRITE,
};
use kira_wire::channels::{AGENT_SESSIONS, TERMINAL_DATA};
use kira_wire::terminal::{
    AdoptArgs, AdoptResult, DefaultCwdResult, HoldResult, OpenArgs, OpenResult, ResizeArgs,
    WriteArgs,
};
use tokio::time::timeout_at;

use crate::args::{self, Kind, Refusal};
use crate::backend::{Backend, CloseCause, Size, Timings};
use crate::local::LocalPty;
use crate::output::{self, Tap, pipe};
use crate::registry::{OpenError, Registry, Reserved};
use crate::seams::{AgentLaunch, Arbiter, Launch, Place, Placed, ScriptLaunch};
use crate::session::{OnEnd, Open};
use crate::shell::{self, App};

const APP_NAME: &str = "Kira Space";
/// The longest the terminals hold a stop: hang-up, kill, then the terminal itself.
const CLOSE_LIMIT: Duration = Duration::from_secs(6);
const MAX_PASSWD: u64 = 1 << 20;

/// What the service is put together with.
#[derive(Default)]
pub struct Options {
    /// Named to programs in the terminal.
    pub app_version: String,
    /// Without one every launch runs on this machine.
    pub place: Option<Arc<dyn Place>>,
    /// Without one an agent's command runs as sent and nothing is recorded.
    pub agents: Option<Arc<dyn AgentLaunch>>,
    /// Without one a script id and a launch token are refused.
    pub scripts: Option<Arc<dyn ScriptLaunch>>,
    /// Without one every write and resize is allowed.
    pub arbiter: Option<Arc<dyn Arbiter>>,
}

pub struct TerminalService {
    registry: Registry,
    options: Options,
    events: Arc<OnceLock<Emitter>>,
    ctx: OnceLock<Ctx>,
}

/// What a launch did before its terminal started, to undo when it does not.
#[derive(Default)]
struct Begun {
    script_run: Option<String>,
    token_taken: bool,
    composed: bool,
}

fn refusal(refusal: Refusal) -> ServiceError {
    let contract = ServiceError::contract;
    match refusal {
        Refusal::NoTerminalId => ServiceError::required("terminalId"),
        Refusal::TerminalIdForm => {
            contract("terminalId must be 1 to 64 characters of letters, digits, _ : -")
        }
        Refusal::NoWindowKey => ServiceError::required("windowKey"),
        Refusal::Size => contract("cols/rows must be within [1, 1000]"),
        Refusal::LaunchKind => contract("launchKind must be shell, agent or script"),
        Refusal::ScriptToken => {
            contract("scriptLaunchToken needs scriptId and at most 64 characters")
        }
        Refusal::AgentToken => {
            contract("agentLaunchToken needs launchKind agent and at most 64 characters")
        }
        Refusal::ScriptIdKind => contract("scriptId needs launchKind script"),
        Refusal::CwdRelative => contract("cwd must be an absolute path"),
        Refusal::CwdMissing => {
            ServiceError::text(codes::BAD_REQUEST, CORE_TERMINAL_CWD_MISSING_BODY.text())
        }
        Refusal::CommandTooLong => command_too_long(),
    }
}

fn command_too_long() -> ServiceError {
    ServiceError::text(
        codes::BAD_REQUEST,
        CORE_TERMINAL_COMMAND_TOO_LONG_BODY.text(),
    )
}

fn refused_open(error: OpenError) -> ServiceError {
    match error {
        OpenError::Duplicate => ServiceError::contract("terminalId is already open"),
        OpenError::Closed => ServiceError::text(
            codes::CONFLICT,
            CORE_DOCKER_EDIT_TERMINAL_WINDOW_CLOSING_BODY.text(),
        ),
    }
}

fn required(value: &str, field: &str) -> Result<(), ServiceError> {
    if value.is_empty() {
        return Err(ServiceError::required(field));
    }
    Ok(())
}

/// The shell of this machine's user, its arguments and its whole environment.
fn local_launch(command: &str, version: &str, launch: Env) -> (PathBuf, Vec<OsString>, Env) {
    // A passwd that cannot be read leaves the default shell.
    let passwd = Files::host()
        .read(Path::new("/etc/passwd"), MAX_PASSWD)
        .ok()
        .map(|(bytes, _)| String::from_utf8_lossy(&bytes).into_owned());
    let shell = shell::choose(
        std::env::var_os("SHELL").as_deref(),
        passwd.as_deref(),
        rustix::process::getuid().as_raw(),
        is_executable,
    );
    let app = App {
        name: APP_NAME,
        version,
    };
    let (argv, env) = shell::local(&shell, command, own_env(), app, launch);
    (shell, argv, env)
}

impl TerminalService {
    pub fn new(options: Options) -> Arc<Self> {
        let events = Arc::new(OnceLock::<Emitter>::new());
        let to = events.clone();
        let registry = Registry::new(
            Arc::new(move |terminal_id, delivery| {
                // Set before the first call, so before the first terminal.
                if let Some(events) = to.get() {
                    let window = delivery.window.clone();
                    events.emit_to(&window, TERMINAL_DATA, output::event(terminal_id, delivery));
                }
            }),
            Timings::default(),
        );
        Arc::new(Self {
            registry,
            options,
            events,
            ctx: OnceLock::new(),
        })
    }

    /// The open terminals.
    pub fn registry(&self) -> &Registry {
        &self.registry
    }

    /// Ends what `key`'s window leaves behind: the holds meant for it, then its terminals.
    pub fn window_closed(&self, key: &str) {
        self.registry.forget_moves(key);
        let closing = self.registry.close_window(key);
        if let Some(ctx) = self.ctx.get() {
            ctx.spawn("terminal window close", async move {
                closing.await;
                Ok(())
            });
        }
    }

    fn default_cwd() -> DefaultCwdResult {
        // A missing home never fails the app's start.
        let home = std::env::var_os("HOME").unwrap_or_default();
        DefaultCwdResult {
            path: home.to_string_lossy().into_owned(),
        }
    }

    fn sessions(&self) -> AgentSessionsEvent {
        let sessions = self.registry.agents().into_iter().map(|agent| {
            let cwd = agent.cwd.to_string_lossy().into_owned();
            AgentSessionWire {
                terminal_id: agent.id,
                cwd,
            }
        });
        AgentSessionsEvent {
            sessions: sessions.collect(),
        }
    }

    async fn open(&self, ctx: &Ctx, args: OpenArgs) -> Result<OpenResult, ServiceError> {
        let remote = args.launch_kind == "agent"
            && (self.options.place.as_ref()).is_some_and(|place| place.in_host(&args.terminal_id));
        let (args, checked) = ctx
            .blocking(move || {
                let checked = args::check(&args, remote, Path::is_dir);
                (args, checked)
            })
            .await?;
        let checked = checked.map_err(refusal)?;
        // Before anything is recorded, so that a window closing meanwhile dooms the open.
        let reserved = self
            .registry
            .reserve(&args.terminal_id, &args.window_key)
            .map_err(refused_open)?;
        let mut begun = Begun::default();
        let started = self
            .start_terminal(ctx, reserved, &args, checked, &mut begun)
            .await;
        if let Err(error) = &started {
            self.undo(&args.terminal_id, &begun, &error.message);
        }
        started
    }

    fn undo(&self, terminal_id: &str, begun: &Begun, why: &str) {
        if let Some(scripts) = &self.options.scripts
            && begun.token_taken
            && begun.script_run.is_none()
        {
            scripts.exited(terminal_id, 0, CloseCause::User);
        }
        if let Some(agents) = &self.options.agents
            && begun.composed
        {
            agents.abort(terminal_id);
        }
        if let Some(scripts) = &self.options.scripts
            && let Some(run) = &begun.script_run
        {
            scripts.failed(run, why);
        }
    }

    async fn start_terminal(
        &self,
        ctx: &Ctx,
        reserved: Reserved,
        args: &OpenArgs,
        checked: args::Launch,
        begun: &mut Begun,
    ) -> Result<OpenResult, ServiceError> {
        let id = args.terminal_id.as_str();
        let (mut cwd, mut command) = (PathBuf::from(&args.cwd), args.command.clone());
        let mut env = Env::new();
        if !args.script_id.is_empty() {
            let scripts = self.options.scripts.as_ref();
            let scripts =
                scripts.ok_or_else(|| ServiceError::contract("scripts are not available"))?;
            let start = scripts
                .begin(&args.script_id, id, &args.script_launch_token)
                .await?;
            begun.script_run = Some(start.run_id);
            (cwd, command, env) = (start.cwd, start.command, start.env);
            if args::too_long(&command) {
                return Err(command_too_long());
            }
        }
        if !args.agent_launch_token.is_empty() {
            let scripts = self.options.scripts.as_ref();
            let scripts = scripts
                .ok_or_else(|| ServiceError::contract("agent launch tokens are not available"))?;
            env = scripts.begin_agent(&args.agent_launch_token, &command, id)?;
            begun.token_taken = true;
        }
        if checked.kind == Kind::Agent
            && let Some(agents) = &self.options.agents
        {
            let (composed, added) = agents.compose(id, &cwd, &command).await?;
            begun.composed = true;
            command = composed;
            env.extend(added);
            // Composing can grow the command past what was checked.
            if args::too_long(&command) {
                return Err(command_too_long());
            }
        }
        let launch = Launch {
            terminal_id: id,
            kind: checked.kind,
            cwd: &cwd,
            command: &command,
            env: &env,
            size: checked.size,
        };
        let placed = match &self.options.place {
            Some(place) => place.backend(launch).await.transpose()?,
            None => None,
        };
        let placed = match placed {
            Some(placed) => placed,
            None => self.local(ctx, &cwd, command, env, checked.size).await?,
        };
        self.register(reserved, args, checked, cwd, placed, begun)
            .await
    }

    /// Starts the child here. The spawn runs on the caller's runtime thread, which lives as long
    /// as the backend: on Linux the child dies with the thread that started it.
    async fn local(
        &self,
        ctx: &Ctx,
        cwd: &Path,
        command: String,
        env: Env,
        size: Size,
    ) -> Result<Placed, ServiceError> {
        let version = self.options.app_version.clone();
        let (shell, argv, env) = ctx
            .blocking(move || local_launch(&command, &version, env))
            .await?;
        let pty = LocalPty::spawn(&argv, env, Some(cwd), size, Timings::default())?;
        let backend: Arc<dyn Backend> = Arc::new(pty);
        Ok(Placed {
            backend,
            shell: shell.to_string_lossy().into_owned(),
        })
    }

    async fn register(
        &self,
        reserved: Reserved,
        args: &OpenArgs,
        checked: args::Launch,
        cwd: PathBuf,
        placed: Placed,
        begun: &Begun,
    ) -> Result<OpenResult, ServiceError> {
        // The service's own context: the terminal outlives the call.
        let tasks = self
            .ctx
            .get()
            .ok_or_else(|| refused_open(OpenError::Closed))?;
        let kind = checked.kind;
        let output = pipe(
            reserved.outlet(),
            self.tap(&args.terminal_id, kind, begun),
            self.after_exit(&args.terminal_id, kind),
        );
        // Before the start: a doomed open ends there, and its end waits for the last batch.
        let flush = output.flush;
        tasks.spawn("terminal output", async move {
            flush.await;
            Ok(())
        });
        let open = Open {
            kind,
            cwd,
            track: track(kind),
            on_data: output.on_data,
            on_end: self.on_end(&args.terminal_id, begun),
            finish: output.finish,
        };
        let (session, end) = reserved
            .start(placed.backend, open)
            .await
            .map_err(refused_open)?;
        tasks.spawn("terminal", async move {
            end.await;
            Ok(())
        });
        if kind == Kind::Agent
            && let Some(arbiter) = &self.options.arbiter
        {
            arbiter.opened(&args.terminal_id, checked.size);
        }
        if begun.composed
            && let Some(agents) = &self.options.agents
        {
            agents.started(&args.terminal_id, session.pid());
        }
        Ok(OpenResult {
            shell: placed.shell,
        })
    }

    fn tap(&self, terminal_id: &str, kind: Kind, begun: &Begun) -> Option<Tap> {
        let arbiter = (self.options.arbiter.clone()).filter(|_| kind == Kind::Agent);
        let scripts = (self.options.scripts.clone()).filter(|_| begun.script_run.is_some());
        if arbiter.is_none() && scripts.is_none() {
            return None;
        }
        let id = terminal_id.to_owned();
        Some(Box::new(move |data| {
            if let Some(arbiter) = &arbiter {
                arbiter.output(&id, data);
            }
            if let Some(scripts) = &scripts {
                scripts.output(&id, data);
            }
        }))
    }

    fn after_exit(&self, terminal_id: &str, kind: Kind) -> Option<Box<dyn FnOnce() + Send>> {
        let arbiter = (self.options.arbiter.clone()).filter(|_| kind == Kind::Agent)?;
        let id = terminal_id.to_owned();
        Some(Box::new(move || arbiter.exited(&id)))
    }

    /// Reports a composed agent session's end, and a script's or continued conversation's.
    fn on_end(&self, terminal_id: &str, begun: &Begun) -> Option<OnEnd> {
        let agents = (self.options.agents.clone()).filter(|_| begun.composed);
        let scripted = begun.script_run.is_some() || begun.token_taken;
        let scripts = (self.options.scripts.clone()).filter(|_| scripted);
        if agents.is_none() && scripts.is_none() {
            return None;
        }
        let id = terminal_id.to_owned();
        Some(Box::new(move |code, cause| {
            if let Some(agents) = agents {
                agents.exited(&id, code, cause);
            }
            if let Some(scripts) = scripts {
                scripts.exited(&id, code, cause);
            }
        }))
    }

    async fn write(&self, ctx: &Ctx, args: WriteArgs) -> Result<(), ServiceError> {
        let id = args.terminal_id.as_str();
        if let Some(arbiter) = &self.options.arbiter
            && !arbiter.allow_write(id)
        {
            return Ok(());
        }
        required(id, "terminalId")?;
        let data = STANDARD
            .decode(&args.data)
            .map_err(|_| ServiceError::contract("data must be base64"))?;
        if let Some(agents) = &self.options.agents {
            agents.input(id, &data);
        }
        // A child that reads nothing holds a write until its terminal closes.
        tokio::select! {
            () = ctx.cancelled() => Ok(()),
            written = self.registry.write(id, data.into()) => Ok(written?),
        }
    }

    async fn resize(&self, args: ResizeArgs) -> Result<(), ServiceError> {
        let id = args.terminal_id.as_str();
        let size = args::size(args.cols, args.rows);
        if let (Ok(size), Some(arbiter)) = (size, &self.options.arbiter)
            && !arbiter.allow_resize(id, size)
        {
            return Ok(());
        }
        required(id, "terminalId")?;
        Ok(self.registry.resize(id, size.map_err(refusal)?).await?)
    }

    fn hold(&self, terminal_id: &str) -> Result<HoldResult, ServiceError> {
        required(terminal_id, "terminalId")?;
        let held = self.registry.hold(terminal_id);
        held.map_err(|error| ServiceError::contract(error.to_string()))
    }

    fn adopt(&self, args: &AdoptArgs) -> Result<AdoptResult, ServiceError> {
        required(&args.terminal_id, "terminalId")?;
        required(&args.window_key, "windowKey")?;
        let adopted = self.registry.adopt(&args.terminal_id, &args.window_key);
        adopted.map_err(|error| ServiceError::contract(error.to_string()))
    }

    /// A terminal no window owns goes to the window that asks.
    fn claim(&self, args: &AdoptArgs) -> Result<AdoptResult, ServiceError> {
        required(&args.terminal_id, "terminalId")?;
        required(&args.window_key, "windowKey")?;
        if !self.registry.reown(&args.terminal_id, "", &args.window_key) {
            return Err(ServiceError::contract(format!(
                "terminal {} is not waiting for a window",
                args.terminal_id
            )));
        }
        self.adopt(args)
    }
}

fn track(kind: Kind) -> Option<&'static Roots> {
    match kind {
        Kind::Agent => Some(&roots::AGENTS),
        Kind::Script => Some(&roots::SCRIPTS),
        Kind::Shell => None,
    }
}

impl Service for TerminalService {
    fn name(&self) -> &'static str {
        "terminal"
    }

    fn register(self: Arc<Self>, to: &mut Methods) {
        to.method(TERMINAL_SERVICE_DEFAULT_CWD, |_: Arc<Self>, _, _| async {
            Ok(Self::default_cwd())
        });
        to.method(
            TERMINAL_SERVICE_OPEN,
            |service: Arc<Self>, ctx, (args,)| async move { service.open(&ctx, args).await },
        );
        to.method(
            TERMINAL_SERVICE_WRITE,
            |service: Arc<Self>, ctx, (args,)| async move { service.write(&ctx, args).await },
        );
        to.method(
            TERMINAL_SERVICE_RESIZE,
            |service: Arc<Self>, _, (args,)| async move { service.resize(args).await },
        );
        to.method(
            TERMINAL_SERVICE_CLOSE,
            |service: Arc<Self>, _, (args,)| async move {
                required(&args.terminal_id, "terminalId")?;
                service.registry.close(&args.terminal_id).await;
                Ok(())
            },
        );
        to.method(
            TERMINAL_SERVICE_HOLD,
            |service: Arc<Self>, _, (args,)| async move { service.hold(&args.terminal_id) },
        );
        to.method(
            TERMINAL_SERVICE_ADOPT,
            |service: Arc<Self>, _, (args,)| async move { service.adopt(&args) },
        );
        to.method(
            TERMINAL_SERVICE_CLAIM,
            |service: Arc<Self>, _, (args,)| async move { service.claim(&args) },
        );
        to.method(
            TERMINAL_SERVICE_RELEASE,
            |service: Arc<Self>, _, (args,)| async move {
                required(&args.terminal_id, "terminalId")?;
                service.registry.release(&args.terminal_id);
                Ok(())
            },
        );
        to.method(
            TERMINAL_SERVICE_AGENT_SESSIONS,
            |service: Arc<Self>, _, _| async move { Ok(service.sessions()) },
        );
    }

    fn start(self: Arc<Self>, ctx: Ctx) -> BoxFuture<'static, Result<(), ServiceError>> {
        // A backend starts a service once.
        self.events.set(ctx.events()).ok();
        self.ctx.set(ctx.clone()).ok();
        let mut changes = self.registry.changes();
        let service = self.clone();
        let told = ctx.clone();
        // One reader, so that an older list never arrives last.
        ctx.spawn("agent terminals", async move {
            loop {
                tokio::select! {
                    () = told.cancelled() => return Ok(()),
                    changed = changes.changed() => {
                        if changed.is_err() {
                            return Ok(());
                        }
                    }
                }
                told.events().emit(AGENT_SESSIONS, service.sessions());
            }
        });
        Box::pin(async { Ok(()) })
    }

    fn stop(self: Arc<Self>) -> BoxFuture<'static, ()> {
        let closing = self.registry.close_all();
        Box::pin(async move {
            if timeout_at(deadline(CLOSE_LIMIT), closing).await.is_err() {
                tracing::warn!(scope = "terminal", "terminals outlived the stop");
            }
        })
    }
}
