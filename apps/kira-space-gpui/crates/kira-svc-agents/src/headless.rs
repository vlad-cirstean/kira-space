//! An unattended run and what it reports.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use futures_util::future::BoxFuture;
use kira_process::run::Env;
use tokio_util::sync::CancellationToken;

use crate::error::AgentError;
use crate::provider::AppConfig;
use crate::spawn::Spawner;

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
