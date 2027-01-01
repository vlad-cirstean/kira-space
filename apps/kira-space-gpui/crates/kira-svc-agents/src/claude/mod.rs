//! Claude Code: the only module that knows the `claude` CLI's flags, output, documents and model
//! names.

mod args;
mod env;
mod facts;
mod hermetic;
mod hooks;
mod install;
mod sandbox;
mod servers;
mod settings;
mod stream;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use tokio_util::sync::CancellationToken;

use crate::error::AgentError;
use crate::headless::{
    Handler, HeadlessExit, HeadlessSpec, ScriptRun, check_spec, login_argv, run_script,
    stderr_writer,
};
use crate::lookup::{self, Cli, Lookup};
use crate::mcp::{McpHost as _, McpTool, ToolLoader};
use crate::provider::{AgentSettings, LaunchKind, NativeConfig};
use crate::roles::cli_roles;
use crate::spawn::{Streamer, Streams};

pub use facts::{ID, default_system_paths};
pub use install::ClaudeInstaller;

pub struct Claude {
    cli: Cli,
    installer: ClaudeInstaller,
}

impl Claude {
    /// `system_paths` are the places probed outside the user's home; the app passes
    /// [`default_system_paths`].
    pub fn new(lookup: Arc<Lookup>, system_paths: Vec<PathBuf>) -> Self {
        let cli = Cli::new(lookup, system_paths, facts::cli_spec);
        Self {
            installer: ClaudeInstaller::new(cli.clone()),
            cli,
        }
    }

    fn render(
        &self,
        settings: &AgentSettings,
        kind: LaunchKind,
    ) -> Result<NativeConfig, AgentError> {
        let home = lookup::home(&self.cli.environ());
        settings::render(settings, kind, home.as_deref())
    }

    async fn headless_run(
        &self,
        cancel: &CancellationToken,
        spec: HeadlessSpec,
        handler: Arc<dyn Handler>,
    ) -> Result<HeadlessExit, AgentError> {
        check_spec("claude", &spec)?;
        // Held to the end of the run.
        let _merged = args::write_merged(&spec)?;
        self.cli.require_run(cancel, spec.bin.as_deref()).await?;
        let own = self.cli.environ();
        let argv = login_argv(&own, &args::headless_script(&spec)?);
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

cli_roles!(
    Claude, product: facts::PRODUCT, missing: missing,
    own: {
        fn headless_label(&self) -> &'static str {
            "claude -p"
        }

        fn model_label(&self, alias: &str) -> String {
            facts::model_label(alias)
        }

        fn streamer(&self) -> Option<&dyn Streamer> {
            Some(self)
        }

        fn tool_loader(&self) -> Option<&dyn ToolLoader> {
            Some(self)
        }

        /// The prompt event carries the whole prompt, a pasted and a launch prompt included.
        fn echoes_prompt(&self) -> bool {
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
);

fn missing() -> AgentError {
    AgentError::new(
        crate::error::ErrorKind::NotFound,
        "Claude Code CLI not found. Install it, then retry.",
    )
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
