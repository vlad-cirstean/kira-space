//! An unattended run and what it reports.

use std::ffi::OsString;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::future::BoxFuture;
use kira_base::sync::lock;
use kira_files::Service;
use kira_process::lines::LineWriter;
use kira_process::probe::{Fault, Output, step};
use kira_process::roots::AGENTS;
use kira_process::run::Env;
use kira_process::shell::{self, quote};
use kira_process::tool::{self, ToolError};
use tokio_util::sync::CancellationToken;

use crate::error::{AgentError, ErrorKind};
use crate::provider::AppConfig;
use crate::spawn::{Child, ChildIo, FlushWriter, LocalSpawner, SpawnError, Spawner, Streams};

/// From SIGTERM to SIGKILL when a run is cancelled or times out.
const STOP_GRACE: Duration = Duration::from_secs(2);
/// The most of a closing result's text a run reports.
const MAX_RESULT_TEXT: usize = 1 << 10;

pub trait Headless: Send + Sync {
    /// Starts the agent, feeds the prompt on stdin and streams parsed output to `handler` until
    /// the exit.
    fn run_headless<'a>(
        &'a self,
        cancel: &'a CancellationToken,
        spec: HeadlessSpec,
        handler: Arc<dyn Handler>,
    ) -> BoxFuture<'a, Result<HeadlessExit, AgentError>>;
    /// Drops the variables that tie a child to an agent session running this app.
    fn scrub_env(&self, environ: Env) -> Env;
    /// Whether a stderr line says the resumed conversation does not exist.
    fn resume_lost(&self, line: &str) -> bool;
}

/// No `Debug`: `env` and `app` can carry a secret.
#[derive(Clone, Default)]
pub struct HeadlessSpec {
    /// The CLI to run (a test points it at a fake); `None` means the provider's.
    pub bin: Option<PathBuf>,
    pub dir: PathBuf,
    /// Goes to stdin: flags that take many values would swallow it as an argument, and stdin keeps
    /// it off argv.
    pub prompt: String,
    /// The proposed id; a provider with a session locator reports its own.
    pub session_id: String,
    /// Continues this session instead of starting `session_id`; empty starts one.
    pub resume: String,
    /// The provider's config files that name MCP servers; the first is Kira's grant.
    pub mcp_configs: Vec<PathBuf>,
    pub config: ConfigScope,
    /// Loads no settings file, only the servers of `mcp_configs`, and denies instead of asking;
    /// overrides `config`.
    pub isolated: bool,
    /// Servers of the user's own config that the agent loads itself; Kira never reads them.
    pub user_mcp: Vec<String>,
    pub grant_mcp: Vec<String>,
    pub model: String,
    pub max_budget_usd: f64,
    /// The built-ins that exist for the run; `None` is no restriction, empty allows none.
    pub tools: Option<Vec<String>>,
    /// Run without a question.
    pub allowed_tools: Vec<String>,
    pub disallowed_tools: Vec<String>,
    pub add_dirs: Vec<PathBuf>,
    pub env: Env,
    pub sandbox: Option<SandboxExec>,
    pub timeout: Duration,
    /// The app's agent context (Markdown); the provider decides how its CLI gets it.
    pub context_file: Option<PathBuf>,
    /// The app's agent settings for this run. Never set on an isolated run.
    pub app: Option<AppConfig>,
    /// Loads none of the user's agent config.
    pub hermetic: bool,
    /// `None` means the local one. Only a streaming provider takes another.
    pub spawner: Option<Arc<dyn Spawner>>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ConfigScope {
    #[default]
    None,
    /// The user's own config only.
    User,
    All,
}

pub const DEFAULT_SANDBOX_BIN: &str = "/usr/bin/sandbox-exec";

/// Wraps the agent. The login shell reads the user's profile first, so the overrides go on an
/// `env` command that runs after it.
#[derive(Clone, Default)]
pub struct SandboxExec {
    /// `None` means [`DEFAULT_SANDBOX_BIN`].
    pub bin: Option<PathBuf>,
    pub profile: String,
    pub env: Vec<(String, String)>,
    /// Names removed from the environment.
    pub unset: Vec<String>,
}

impl SandboxExec {
    /// The shell words put in front of the agent's command.
    pub fn words(&self) -> Vec<String> {
        let bin = self
            .bin
            .as_ref()
            .map_or(DEFAULT_SANDBOX_BIN.into(), |bin| bin.to_string_lossy());
        let mut words = env_words(&self.unset, &self.env);
        words.extend([quote(&bin), "-f".to_owned(), quote(&self.profile)]);
        words
    }
}

/// The words of an `env` command that removes `unset` and sets `set`.
/// What no provider runs: `name` prefixes the refusal.
pub fn check_spec(name: &str, spec: &HeadlessSpec) -> Result<(), AgentError> {
    let refuse = |why: &str| Err(AgentError::failed(format!("{name}: {why}")));
    if spec.timeout.is_zero() {
        return refuse("HeadlessSpec.Timeout must be positive");
    }
    let app_mcp = spec
        .app
        .as_ref()
        .is_some_and(|app| app.files.contains_key("mcp"));
    if spec.isolated && app_mcp {
        return refuse("an isolated run takes no app mcp file");
    }
    if spec.hermetic && !spec.user_mcp.is_empty() {
        return refuse("a hermetic run loads no user MCP servers");
    }
    Ok(())
}

/// The argument list that runs `script` under the login shell `own` names.
pub fn login_argv(own: &Env, script: &str) -> Vec<OsString> {
    let (shell, login) = shell::resolve(
        kira_process::env_value(own, "SHELL"),
        kira_process::locate::is_executable,
    );
    shell::argv(&shell, login, script)
}

pub fn env_words(unset: &[String], set: &[(String, String)]) -> Vec<String> {
    let mut words = vec!["/usr/bin/env".to_owned()];
    for name in unset {
        words.extend(["-u".to_owned(), quote(name)]);
    }
    words.extend(
        set.iter()
            .map(|(name, value)| quote(&format!("{name}={value}"))),
    );
    words
}

/// A file of one run, removed on drop.
pub struct RemoveOnDrop(pub PathBuf);

impl Drop for RemoveOnDrop {
    fn drop(&mut self) {
        if let Err(error) = Service::host().remove(&self.0) {
            tracing::warn!(scope = "harness", err = %error, "agent: run file left behind");
        }
    }
}

/// Why a captured command gave no output.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CaptureError {
    TimedOut,
    Exit(i32),
    Other(String),
}

impl fmt::Display for CaptureError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TimedOut => f.write_str("timed out"),
            Self::Exit(code) => write!(f, "exit code {code}"),
            Self::Other(why) => f.write_str(why),
        }
    }
}

/// The stdout of a short command that gets no input.
pub async fn capture(
    cancel: &CancellationToken,
    program: &Path,
    args: &[OsString],
    dir: Option<&Path>,
    env: &Env,
    limit: Duration,
) -> Result<String, CaptureError> {
    let mut stdout = Vec::new();
    let out = &mut stdout;
    let (_, fault) = step(cancel, limit, |token| async move {
        let ran = tool::run_io(&token, program, args, dir, Some(env), &[]).await;
        *out = ran.stdout;
        ran.result.map(|()| Output::default())
    })
    .await;
    match fault {
        None => Ok(String::from_utf8_lossy(&stdout).into_owned()),
        Some(Fault::Timeout) => Err(CaptureError::TimedOut),
        Some(Fault::Start(ToolError::Exit { code, .. })) => Err(CaptureError::Exit(code)),
        Some(Fault::Start(error)) => Err(CaptureError::Other(error.to_string())),
        Some(Fault::Cancelled) => Err(CaptureError::Other(ToolError::Cancelled.to_string())),
        Some(Fault::Exit) => Err(CaptureError::Other("exit".to_owned())),
    }
}

/// [`capture`] of `script` under the login shell of `env`, as a terminal would run it.
pub async fn capture_script(
    cancel: &CancellationToken,
    script: &str,
    dir: Option<&Path>,
    env: &Env,
    limit: Duration,
) -> Result<String, CaptureError> {
    let (shell, login) = shell::resolve(
        kira_process::env_value(env, "SHELL"),
        kira_process::locate::is_executable,
    );
    let argv = shell::argv(&shell, login, script);
    capture(cancel, &shell, &argv[1..], dir, env, limit).await
}

/// `text` in at most [`MAX_RESULT_TEXT`] bytes, a cut one ending with `…`.
pub fn cap_result(mut text: String) -> String {
    if text.len() > MAX_RESULT_TEXT {
        text.truncate(text.floor_char_boundary(MAX_RESULT_TEXT));
        text.push('…');
    }
    text
}

/// Stderr as log lines; blank ones are dropped. `turn` keeps the calls of one run apart.
pub fn stderr_writer(handler: Arc<dyn Handler>, turn: Arc<Mutex<()>>) -> Box<dyn FlushWriter> {
    Box::new(LineWriter::new(move |text: String| {
        let _turn = lock(&turn);
        if !text.trim().is_empty() {
            handler.on_line(Line {
                stream: STREAM_STDERR,
                text,
            });
        }
    }))
}

/// One agent command to run to its end.
pub struct ScriptRun {
    pub argv: Vec<OsString>,
    pub env: Env,
    pub dir: PathBuf,
    /// Goes to stdin.
    pub prompt: String,
    pub timeout: Duration,
    /// `None` means the local one.
    pub spawner: Option<Arc<dyn Spawner>>,
}

/// Runs `run`, feeds its output to `streams` and flushes them. A local child is tracked for the
/// metrics sampler.
pub async fn run_script(
    cancel: &CancellationToken,
    run: ScriptRun,
    mut streams: Streams,
    handler: &Arc<dyn Handler>,
) -> Result<HeadlessExit, AgentError> {
    let dir = run.dir;
    let spawner = run.spawner.unwrap_or_else(|| Arc::new(LocalSpawner));
    let mut stdout = |bytes: &[u8]| streams.stdout.write(bytes);
    let mut stderr = |bytes: &[u8]| streams.stderr.write(bytes);
    let child = Child {
        argv: run.argv,
        env: run.env,
        dir: Some(dir.clone()),
        stdin: run.prompt.into_bytes(),
        io: ChildIo {
            stdout: &mut stdout,
            stderr: &mut stderr,
            timeout: run.timeout,
            grace: STOP_GRACE,
        },
        on_start: Some(Box::new(|pid| {
            let tracked = AGENTS.track(pid);
            handler.on_start(pid.as_raw_nonzero().get());
            Box::new(tracked)
        })),
    };
    let exit = spawner.run(cancel, child).await;
    streams.stdout.flush();
    streams.stderr.flush();
    let exit = exit.map_err(|error| {
        let kind = match error {
            SpawnError::Detached => ErrorKind::Detached,
            SpawnError::Start(_) | SpawnError::Failed(_) => ErrorKind::Failed,
        };
        AgentError::new(kind, error.to_string())
    })?;
    if exit.incomplete {
        tracing::warn!(
            scope = "harness",
            dir = %dir.display(),
            "agent: headless output may be incomplete"
        );
    }
    Ok(HeadlessExit {
        code: exit.code,
        timed_out: exit.timed_out,
        cancelled: exit.cancelled,
    })
}

/// Log streams, as the stored log chunks name them.
pub const STREAM_STDOUT: &str = "stdout";
pub const STREAM_STDERR: &str = "stderr";
pub const STREAM_EVENT: &str = "event";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub stream: &'static str,
    pub text: String,
}

/// Receives parsed output. Calls of one run never overlap.
pub trait Handler: Send + Sync {
    fn on_start(&self, _pid: i32) {}
    fn on_line(&self, _line: Line) {}
    /// The closing result of the run.
    fn on_result(&self, _result: RunResult) {}
    /// The conversation id the agent assigned, once; only a provider with a session locator.
    fn on_session_id(&self, _id: &str) {}
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HeadlessExit {
    pub code: i32,
    pub timed_out: bool,
    pub cancelled: bool,
}

/// One rate-limit window.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RateWindow {
    /// 0 to 100.
    pub used_percent: f64,
    /// Unix seconds.
    pub resets_at: i64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RateLimits {
    pub five_hour: Option<RateWindow>,
    pub seven_day: Option<RateWindow>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ResultEnd {
    #[default]
    Done,
    Budget,
    MaxTurns,
    Error,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RunResult {
    pub end: ResultEnd,
    pub cost_usd: Option<f64>,
    pub denials: Vec<String>,
    pub text: String,
}
