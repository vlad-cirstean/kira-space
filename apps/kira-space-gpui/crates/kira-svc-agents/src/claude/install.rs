//! Registers MCP servers with the CLI: argument lists only, never a shell and never the CLI's
//! config files. The server carries the path of Kira's header helper, never a token.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use futures_util::future::BoxFuture;
use kira_process::probe::{Fault, Output, step};
use kira_process::shell::quote;
use kira_process::tool::{self, ToolError};
use kira_wire::door::{InstallResult, InstallStatus};
use serde::Serialize;
use tokio_util::sync::CancellationToken;

use crate::claude::facts;
use crate::lookup::Lookup;
use crate::mcp::{
    Installer, JsonInstaller, MCP_CALL_TIMEOUT, OUTCOME_INSTALL_FAILED, OUTCOME_INSTALLED,
    OUTCOME_NOT_FOUND,
};

const TIMEOUT: Duration = Duration::from_secs(30);
/// What the CLI says when `remove` finds nothing, which is fine.
const NOT_REGISTERED: &str = "No MCP server named";

pub struct ClaudeInstaller {
    lookup: Arc<Lookup>,
    system_paths: Vec<PathBuf>,
}

#[derive(Serialize)]
struct HttpServer<'a> {
    #[serde(rename = "type")]
    kind: &'static str,
    url: &'a str,
    /// Quoted: the CLI splits it into words, and a path can hold a space.
    #[serde(rename = "headersHelper")]
    headers_helper: String,
    /// Milliseconds; without it the CLI cuts an MCP call at 60 s.
    timeout: u128,
}

fn http_server(url: &str, helper_path: &Path) -> Result<String, serde_json::Error> {
    serde_json::to_string(&HttpServer {
        kind: "http",
        url,
        headers_helper: quote(&helper_path.to_string_lossy()),
        timeout: MCP_CALL_TIMEOUT.as_millis(),
    })
}

fn outcome(outcome: &str, detail: impl Into<String>, probed: Vec<String>) -> InstallResult {
    InstallResult {
        outcome: outcome.to_owned(),
        detail: detail.into(),
        probed,
    }
}

impl ClaudeInstaller {
    pub fn new(lookup: Arc<Lookup>, system_paths: Vec<PathBuf>) -> Self {
        Self {
            lookup,
            system_paths,
        }
    }

    /// Resolved at each call, so a CLI installed after [`Installer::status`] still works.
    fn find(&self) -> kira_process::locate::Located {
        let env = self.lookup.environ();
        self.lookup.find(&facts::cli_spec(&env, &self.system_paths))
    }

    async fn run(
        &self,
        cancel: &CancellationToken,
        path: &Path,
        args: &[&str],
        extra_env: &[(String, String)],
    ) -> Result<(), (String, bool)> {
        let mut env = self.lookup.environ();
        env.extend(
            extra_env
                .iter()
                .map(|(name, value)| (OsString::from(name), OsString::from(value))),
        );
        let (_, fault) = step(cancel, TIMEOUT, |token| async move {
            let out = tool::run_io(&token, path, args, None, Some(&env), &[]).await;
            out.result.map(|()| Output::default())
        })
        .await;
        match fault {
            None => Ok(()),
            Some(Fault::Timeout) => Err(("timed out".to_owned(), false)),
            Some(Fault::Start(error)) => {
                let unregistered = matches!(
                    &error,
                    ToolError::Exit { stderr, .. } if stderr.contains(NOT_REGISTERED)
                );
                Err((error.to_string(), unregistered))
            }
            Some(Fault::Cancelled) => Err((ToolError::Cancelled.to_string(), false)),
            Some(Fault::Exit) => Err(("exit".to_owned(), false)),
        }
    }

    /// Replaces a registration of the same name.
    async fn register(
        &self,
        cancel: &CancellationToken,
        name: &str,
        server: &str,
        extra_env: &[(String, String)],
    ) -> InstallResult {
        let found = self.find();
        let Some(claude) = found.path else {
            return outcome(OUTCOME_NOT_FOUND, "", found.probed);
        };
        let remove = ["mcp", "remove", "--scope", "user", name];
        if let Err((detail, false)) = self.run(cancel, &claude, &remove, extra_env).await {
            return outcome(OUTCOME_INSTALL_FAILED, detail, found.probed);
        }
        let add = ["mcp", "add-json", "--scope", "user", name, server];
        match self.run(cancel, &claude, &add, extra_env).await {
            Ok(()) => outcome(OUTCOME_INSTALLED, "", found.probed),
            Err((detail, _)) => outcome(OUTCOME_INSTALL_FAILED, detail, found.probed),
        }
    }
}

impl Installer for ClaudeInstaller {
    fn status(&self) -> InstallStatus {
        let found = self.find();
        InstallStatus {
            path: found
                .path
                .map(|path| path.display().to_string())
                .unwrap_or_default(),
            probed: found.probed,
        }
    }

    fn install<'a>(
        &'a self,
        cancel: &'a CancellationToken,
        name: &'a str,
        url: &'a str,
        helper_path: &'a Path,
    ) -> BoxFuture<'a, InstallResult> {
        Box::pin(async move {
            // The CLI would resolve a relative path against its own folder.
            if !helper_path.is_absolute() {
                let detail = "internal error: header helper path is not absolute";
                return outcome(OUTCOME_INSTALL_FAILED, detail, Vec::new());
            }
            match http_server(url, helper_path) {
                Ok(server) => self.register(cancel, name, &server, &[]).await,
                Err(error) => outcome(OUTCOME_INSTALL_FAILED, error.to_string(), Vec::new()),
            }
        })
    }

    fn command(&self, name: &str, url: &str, helper_path: &Path) -> String {
        let name = quote(name);
        let server = http_server(url, helper_path).unwrap_or_default();
        format!(
            "claude mcp remove --scope user {name} 2>/dev/null; claude mcp add-json --scope user {name} {}",
            quote(&server)
        )
    }

    fn json(&self) -> Option<&dyn JsonInstaller> {
        Some(self)
    }
}

impl JsonInstaller for ClaudeInstaller {
    fn install_json<'a>(
        &'a self,
        cancel: &'a CancellationToken,
        name: &'a str,
        server: &'a str,
        extra_env: &'a [(String, String)],
    ) -> BoxFuture<'a, InstallResult> {
        Box::pin(async move {
            if let Err(error) = serde_json::from_str::<serde::de::IgnoredAny>(server) {
                return outcome(OUTCOME_INSTALL_FAILED, error.to_string(), Vec::new());
            }
            self.register(cancel, name, server, extra_env).await
        })
    }
}
