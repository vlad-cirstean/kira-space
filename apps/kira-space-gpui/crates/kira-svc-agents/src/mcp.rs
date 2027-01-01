//! MCP wiring: servers, tool policy, the list of the user's own servers and the install.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

use futures_util::future::BoxFuture;
use kira_process::locate::Located;
use kira_process::run::Env;
use kira_wire::door::{InstallResult, InstallStatus};
use kira_wire::harness::UserServer;
use tokio_util::sync::CancellationToken;
use url::{Position, Url};

use crate::error::AgentError;

/// The longest an MCP tool holds a call.
pub const MCP_CALL_TIMEOUT: Duration = Duration::from_secs(35 * 60);

/// No `Debug`: `headers` and `env` can carry a secret.
#[derive(Clone, Default, PartialEq)]
pub struct McpServer {
    pub name: String,
    pub url: String,
    pub headers: BTreeMap<String, String>,
    pub command: String,
    pub args: Vec<String>,
    pub env: BTreeMap<String, String>,
    /// Caps one tool call; `None` leaves the agent's default.
    pub timeout: Option<Duration>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct McpTool {
    pub server: String,
    pub tool: String,
}

/// The tools of a script in Kira's tool vocabulary (Claude's built-in names).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ToolPolicy {
    pub builtins: Vec<String>,
    pub bash_patterns: Vec<String>,
    /// The user's servers and their chosen tools.
    pub mcp: Vec<McpTools>,
    /// Names already rendered, appended last.
    pub extra: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct McpTools {
    pub server: String,
    /// Grants every tool of the server; `tools` is then empty.
    pub all_tools: bool,
    pub tools: Vec<String>,
}

/// The tool lists of one run, in the agent's names.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ToolArgs {
    pub tools: Vec<String>,
    pub allowed: Vec<String>,
}

/// A tool's name in Kira's vocabulary, which is also Claude's.
pub fn kira_tool_name(tool: &McpTool) -> String {
    format!("mcp__{}__{}", tool.server, tool.tool)
}

/// The built-ins that exist, and the exact allow list: built-ins with Bash narrowed to the
/// patterns, the chosen MCP tools, then the extra names, each once. Names are Kira's.
pub fn tool_args(policy: &ToolPolicy) -> ToolArgs {
    let narrowed = policy.builtins.iter().flat_map(|tool| {
        if tool == "Bash" && !policy.bash_patterns.is_empty() {
            let narrow = |pattern: &String| format!("Bash({pattern})");
            policy.bash_patterns.iter().map(narrow).collect()
        } else {
            vec![tool.clone()]
        }
    });
    let chosen = policy.mcp.iter().flat_map(|server| {
        if server.all_tools {
            return vec![format!("mcp__{}", server.server)];
        }
        let name = |tool: &String| {
            kira_tool_name(&McpTool {
                server: server.server.clone(),
                tool: tool.clone(),
            })
        };
        server.tools.iter().map(name).collect()
    });
    let mut allowed: Vec<String> = Vec::new();
    for tool in narrowed.chain(chosen).chain(policy.extra.iter().cloned()) {
        if !allowed.contains(&tool) {
            allowed.push(tool);
        }
    }
    ToolArgs {
        tools: policy.builtins.clone(),
        allowed,
    }
}

/// The status word of a CLI's health report, from the text after its status mark.
pub fn status_word(text: &str) -> &'static str {
    let text = text.trim().to_lowercase();
    if text.starts_with("connected") {
        "connected"
    } else if text.contains("needs") || text.contains("authenticat") {
        "needsAuth"
    } else if text.starts_with("failed") {
        "failed"
    } else if text.starts_with("pending") || text.starts_with("connecting") {
        "pending"
    } else {
        "unknown"
    }
}

/// Host and port of `url`, without user info; empty for text that is no URL.
pub fn url_host(url: &str) -> String {
    Url::parse(url.trim())
        .map(|url| url[Position::BeforeHost..Position::AfterPort].to_owned())
        .unwrap_or_default()
}

/// The base name of a command line's program.
pub fn program_name(command: &str) -> String {
    let first = command.split(' ').next().unwrap_or_default();
    Path::new(first).file_name().map_or_else(
        || first.to_owned(),
        |name| name.to_string_lossy().into_owned(),
    )
}

/// MCP wiring in the provider's formats.
pub trait McpHost: Send + Sync {
    fn mcp_config(&self, servers: &[McpServer]) -> Result<Vec<u8>, AgentError>;
    fn mcp_tool_name(&self, tool: &McpTool) -> String;
    fn tool_args(&self, policy: &ToolPolicy) -> ToolArgs;
    /// How the CLI lists the user's own servers.
    fn list_command(&self) -> &dyn ListCommand;
    fn installer(&self) -> &dyn Installer;

    fn tool_names(&self, tools: &[McpTool]) -> Vec<String> {
        tools.iter().map(|tool| self.mcp_tool_name(tool)).collect()
    }
}

/// A provider that lists MCP tools lazily.
pub trait ToolLoader: Send + Sync {
    /// Makes the agent load exactly `tools` before its first call.
    fn load_hint(&self, tools: &[McpTool]) -> String;
}

/// The CLI command that lists the user's servers, and its parser. Kira never reads the agent's
/// config files for this.
pub trait ListCommand: Send + Sync {
    /// The agent's name in a failure text.
    fn label(&self) -> &'static str;
    /// The script for the login shell.
    fn script(&self) -> &'static str;
    /// The environment of the child.
    fn env(&self, environ: Env) -> Env {
        environ
    }
    /// Keeps name, transport, host or command name and status; the rest of a line is dropped.
    /// `None`: the output is not a server list.
    fn parse(&self, out: &str) -> Option<Vec<UserServer>>;
}

/// The CLI was found and registered the server.
pub const OUTCOME_INSTALLED: &str = "installed";
/// No CLI at any probed place. Not a failure: the command is on screen to copy.
pub const OUTCOME_NOT_FOUND: &str = "notFound";
/// The CLI was found and failed, or did not start.
pub const OUTCOME_INSTALL_FAILED: &str = "installFailed";

/// The state of an install over what the lookup found.
pub fn install_status(found: Located) -> InstallStatus {
    InstallStatus {
        path: found
            .path
            .map(|path| path.display().to_string())
            .unwrap_or_default(),
        probed: found.probed,
    }
}

/// Registers MCP servers with the agent's CLI. An attempt is a value a pane renders, never an
/// error.
pub trait Installer: Send + Sync {
    /// The state before a click; an install resolves everything again.
    fn status(&self) -> InstallStatus;
    fn install<'a>(
        &'a self,
        cancel: &'a CancellationToken,
        name: &'a str,
        url: &'a str,
        helper_path: &'a Path,
    ) -> BoxFuture<'a, InstallResult>;
    /// The text of the install to copy; never run.
    fn command(&self, name: &str, url: &str, helper_path: &Path) -> String;
    fn json(&self) -> Option<&dyn JsonInstaller> {
        None
    }
}

/// Registers a server from the CLI's own JSON document, replacing one of the same name.
pub trait JsonInstaller: Send + Sync {
    fn install_json<'a>(
        &'a self,
        cancel: &'a CancellationToken,
        name: &'a str,
        server: &'a str,
        extra_env: &'a [(String, String)],
    ) -> BoxFuture<'a, InstallResult>;
}
