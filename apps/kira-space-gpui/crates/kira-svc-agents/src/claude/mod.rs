//! Claude Code: the only module that knows the `claude` CLI's flags, output, documents and model
//! names.

mod args;
mod env;
mod facts;
mod hermetic;
mod install;
mod sandbox;
mod servers;
mod settings;
mod stream;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use futures_util::future::BoxFuture;
use kira_process::run::Env;
use kira_process::shell;
use tokio_util::sync::CancellationToken;

use crate::error::AgentError;
use crate::headless::{
    Handler, Headless, HeadlessExit, HeadlessSpec, ScriptRun, run_script, stderr_writer,
};
use crate::interactive::{Interactive, InteractiveSpec, Launch};
use crate::lookup::{self, Lookup};
use crate::mcp::{
    Installer, ListCommand, McpHost, McpServer, McpTool, ToolArgs, ToolLoader, ToolPolicy,
    kira_tool_name, tool_args,
};
use crate::provider::{
    AgentSettings, Catalog, LaunchKind, Locator, NativeConfig, Provider, SettingsHost,
};
use crate::sandbox::{
    ApiHosts, SandboxDenyInput, SandboxNeeds, Sandboxed, Spellings, sandbox_denies,
};
use crate::spawn::{Streamer, Streams};

pub use facts::{ID, default_system_paths};
pub use install::ClaudeInstaller;

pub struct Claude {
    lookup: Arc<Lookup>,
    system_paths: Vec<PathBuf>,
    installer: ClaudeInstaller,
}

impl Claude {
    /// `system_paths` are the places probed outside the user's home; the app passes
    /// [`default_system_paths`].
    pub fn new(lookup: Arc<Lookup>, system_paths: Vec<PathBuf>) -> Self {
        Self {
            installer: ClaudeInstaller::new(Arc::clone(&lookup), system_paths.clone()),
            lookup,
            system_paths,
        }
    }

    fn home(&self) -> Option<PathBuf> {
        lookup::home(&self.lookup.environ())
    }

    async fn headless_run(
        &self,
        cancel: &CancellationToken,
        spec: HeadlessSpec,
        handler: Arc<dyn Handler>,
    ) -> Result<HeadlessExit, AgentError> {
        let refuse = |why: &str| Err(AgentError::failed(format!("claude: {why}")));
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
        // Held to the end of the run.
        let _merged = args::write_merged(&spec)?;
        let bin = spec
            .bin
            .as_ref()
            .map(|bin| bin.to_string_lossy())
            .unwrap_or_default();
        self.locate(cancel, &bin).await?;
        let own = self.lookup.environ();
        let (shell, login) = shell::resolve(
            kira_process::env_value(&own, "SHELL"),
            kira_process::locate::is_executable,
        );
        let argv = shell::argv(&shell, login, &args::headless_script(&spec)?);
        let mut environ = if spec.env.is_empty() {
            own
        } else {
            spec.env.clone()
        };
        environ.push(env::mcp_tool_timeout());
        if spec.hermetic {
            environ.extend(hermetic::env());
        }
        let run = ScriptRun {
            argv,
            env: environ,
            dir: spec.dir,
            prompt: spec.prompt,
            timeout: spec.timeout,
            spawner: spec.spawner,
        };
        run_script(cancel, run, self.streams(Arc::clone(&handler)), &handler).await
    }
}

impl Provider for Claude {
    fn id(&self) -> &'static str {
        facts::ID
    }

    fn label(&self) -> &'static str {
        facts::LABEL
    }

    fn command(&self) -> &'static str {
        facts::COMMAND
    }

    fn product_label(&self) -> &'static str {
        facts::PRODUCT
    }

    fn headless_label(&self) -> &'static str {
        "claude -p"
    }

    fn model_label(&self, alias: &str) -> String {
        facts::model_label(alias)
    }

    fn models(&self) -> Catalog {
        facts::catalog()
    }

    fn headless(&self) -> Option<&dyn Headless> {
        Some(self)
    }

    fn streamer(&self) -> Option<&dyn Streamer> {
        Some(self)
    }

    fn settings_host(&self) -> Option<&dyn SettingsHost> {
        Some(self)
    }

    fn tool_loader(&self) -> Option<&dyn ToolLoader> {
        Some(self)
    }

    /// The prompt event carries the whole prompt, a pasted and a launch prompt included.
    fn echoes_prompt(&self) -> bool {
        true
    }

    fn reports_hooks(&self) -> bool {
        true
    }

    /// The status line carries the 5-hour and weekly windows.
    fn usage_windows(&self) -> bool {
        true
    }

    /// The CLI keeps a resumed conversation's recorded prompt until it compacts.
    fn keeps_context_on_resume(&self) -> bool {
        true
    }
}

impl Locator for Claude {
    fn locate<'a>(
        &'a self,
        cancel: &'a CancellationToken,
        bin: &'a str,
    ) -> BoxFuture<'a, Result<PathBuf, AgentError>> {
        Box::pin(async move {
            let env = self.lookup.environ();
            let spec = facts::cli_spec(&env, &self.system_paths);
            self.lookup.require(cancel, &spec, bin).await
        })
    }

    fn available(&self) -> Result<(), AgentError> {
        let env = self.lookup.environ();
        let spec = facts::cli_spec(&env, &self.system_paths);
        match self.lookup.find(&spec).path {
            Some(_) => Ok(()),
            None => Err(AgentError::new(
                crate::error::ErrorKind::NotFound,
                "Claude Code CLI not found. Install it, then retry.",
            )),
        }
    }
}

impl Interactive for Claude {
    fn interactive_command(&self, spec: &InteractiveSpec) -> Launch {
        args::interactive(spec)
    }

    fn with_prompt(&self, command: &str, prompt: &str) -> String {
        args::with_prompt(command, prompt)
    }
}

impl Sandboxed for Claude {
    fn sandbox_needs(&self, home: &Path, bin: Option<&Path>) -> SandboxNeeds {
        sandbox::needs(home, bin)
    }

    fn sandbox_denies(&self, input: &SandboxDenyInput, spellings: Spellings<'_>) -> Vec<String> {
        sandbox_denies(input, spellings)
    }

    fn api_hosts(&self, getenv: &dyn Fn(&str) -> Option<String>) -> ApiHosts {
        sandbox::api_hosts(getenv)
    }
}

impl McpHost for Claude {
    fn mcp_config(&self, servers: &[McpServer]) -> Result<Vec<u8>, AgentError> {
        servers::mcp_config(servers)
    }

    fn mcp_tool_name(&self, tool: &McpTool) -> String {
        kira_tool_name(tool)
    }

    fn tool_args(&self, policy: &ToolPolicy) -> ToolArgs {
        tool_args(policy)
    }

    fn list_command(&self) -> &dyn ListCommand {
        &servers::ListServers
    }

    fn installer(&self) -> &dyn Installer {
        &self.installer
    }
}

impl ToolLoader for Claude {
    /// The CLI defers MCP tools until `ToolSearch` loads them.
    fn load_hint(&self, tools: &[McpTool]) -> String {
        if tools.is_empty() {
            return String::new();
        }
        format!(
            "Load the tools first: ToolSearch with query \"select:{}\".",
            self.tool_names(tools).join(",")
        )
    }
}

impl SettingsHost for Claude {
    fn settings_schema(&self) -> &'static str {
        settings::SCHEMA
    }

    fn render_settings(
        &self,
        settings: &AgentSettings,
        kind: LaunchKind,
    ) -> Result<NativeConfig, AgentError> {
        settings::render(settings, kind, self.home().as_deref())
    }

    fn kira_adds(&self) -> Vec<String> {
        settings::kira_adds()
    }
}

impl Headless for Claude {
    fn run_headless<'a>(
        &'a self,
        cancel: &'a CancellationToken,
        spec: HeadlessSpec,
        handler: Arc<dyn Handler>,
    ) -> BoxFuture<'a, Result<HeadlessExit, AgentError>> {
        Box::pin(self.headless_run(cancel, spec, handler))
    }

    fn scrub_env(&self, environ: Env) -> Env {
        env::scrub(environ)
    }

    fn resume_lost(&self, line: &str) -> bool {
        stream::resume_lost(line)
    }
}

impl Streamer for Claude {
    fn streams(&self, handler: Arc<dyn Handler>) -> Streams {
        let turn = Arc::new(Mutex::new(()));
        let stderr = stderr_writer(Arc::clone(&handler), Arc::clone(&turn));
        let stdout = kira_process::lines::LineWriter::new(move |raw: String| {
            let _turn = kira_base::sync::lock(&turn);
            if let Some(result) = stream::parse_result(&raw) {
                handler.on_result(result);
            }
            for line in stream::parse_line(&raw) {
                handler.on_line(line);
            }
        });
        Streams {
            stdout: Box::new(stdout),
            stderr,
        }
    }
}

#[cfg(test)]
mod tests;
