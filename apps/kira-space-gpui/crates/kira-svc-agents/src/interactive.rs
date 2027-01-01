//! A terminal session of an agent.

use std::path::PathBuf;

use kira_process::run::Env;

use crate::headless::SandboxExec;
use crate::provider::AppConfig;

pub trait Interactive: Send + Sync {
    fn interactive_command(&self, spec: &InteractiveSpec) -> Launch;
    fn with_prompt(&self, command: &str, prompt: &str) -> String;
}

/// No `Debug`: `env` can carry a secret.
#[derive(Clone, Default)]
pub struct Launch {
    /// The shell command line.
    pub command: String,
    /// Variables of the agent process; never sent to a view.
    pub env: Env,
    /// Empty when only known after the launch.
    pub session_id: String,
    /// The Kira-written config file a hook listener extends in place.
    pub config_file: Option<PathBuf>,
    /// Folders the hook listener grants through its settings, not through the command.
    pub add_dirs: Vec<PathBuf>,
}

#[derive(Clone, Default)]
pub struct InteractiveSpec {
    pub bin: Option<PathBuf>,
    /// The proposed id of a new session, and the id of a resumed one.
    pub session_id: String,
    pub resume: bool,
    pub add_dirs: Vec<PathBuf>,
    /// A file with the provider's MCP document; passed as a flag or a variable.
    pub mcp_config: Option<PathBuf>,
    pub allowed_tools: Vec<String>,
    /// The app's agent context (Markdown) for this launch.
    pub context_file: Option<PathBuf>,
    /// The session brief, for a provider that takes one as a file.
    pub brief_file: Option<PathBuf>,
    pub app: Option<AppConfig>,
    /// Loads none of the user's own agent config.
    pub hermetic: bool,
    /// A Kira-owned folder with mode 0700 that an isolator filled for this launch.
    pub isolation_dir: Option<PathBuf>,
    pub sandbox: Option<SandboxExec>,
    pub disallowed_tools: Vec<String>,
    /// Empty leaves the provider's default.
    pub model: String,
    pub effort: String,
}
