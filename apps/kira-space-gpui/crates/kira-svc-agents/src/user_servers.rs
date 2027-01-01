//! The list of the user's own MCP servers, one state for both CLIs.
//!
//! A list is trusted for a short time. The presence check reuses it longer, since names change
//! rarely while a picker wants fresh health. A failed listing keeps the old names.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use kira_base::clock::Clock;
use kira_process::probe::Cache;
use kira_process::run::Env;
use kira_wire::harness::UserServer;
use tokio_util::sync::CancellationToken;

use crate::error::AgentError;
use crate::headless::capture_script;
use crate::mcp::ListCommand;
use crate::provider::Locator;

pub const LIST_TTL: Duration = Duration::from_secs(30);
pub const PRESENCE_TTL: Duration = Duration::from_secs(5 * 60);
const LIST_TIMEOUT: Duration = Duration::from_secs(30);

/// The lists of one CLI, per folder.
pub struct UserServers {
    lists: Cache<Vec<UserServer>>,
    list_ttl: Duration,
    presence_ttl: Duration,
}

fn has_all(servers: &[UserServer], want: &[String]) -> bool {
    want.iter()
        .all(|name| servers.iter().any(|server| server.name == *name))
}

fn key(dir: &Path) -> String {
    dir.to_string_lossy().into_owned()
}

impl UserServers {
    /// The app passes [`LIST_TTL`] and [`PRESENCE_TTL`]; zero never reuses a list.
    pub fn new(clock: Arc<dyn Clock>, list_ttl: Duration, presence_ttl: Duration) -> Self {
        Self {
            lists: Cache::new(clock, move |_| list_ttl),
            list_ttl,
            presence_ttl,
        }
    }

    /// The list of `dir` while it is trusted.
    pub fn fresh(&self, dir: &Path) -> Option<Vec<UserServer>> {
        self.lists.within(&key(dir), self.list_ttl)
    }

    /// The list that answers whether `want` exist: a trusted one, or an older one with every name.
    pub fn present(&self, dir: &Path, want: &[String]) -> Option<Vec<UserServer>> {
        self.lists
            .within(&key(dir), self.presence_ttl)
            .filter(|servers| has_all(servers, want))
            .or_else(|| self.fresh(dir))
    }

    /// A list of any age that has every name of `want`.
    pub fn complete(&self, dir: &Path, want: &[String]) -> Option<Vec<UserServer>> {
        self.lists
            .peek(&key(dir))
            .filter(|servers| has_all(servers, want))
    }

    pub fn store(&self, dir: &Path, servers: Vec<UserServer>) {
        self.lists.put(&key(dir), servers);
    }

    /// The old names of `dir` with an unknown status, never an empty list in their place.
    pub fn failed(&self, dir: &Path) -> Option<Vec<UserServer>> {
        let mut servers = self.lists.peek(&key(dir))?;
        for server in &mut servers {
            server.status = "unknown".to_owned();
        }
        Some(servers)
    }

    /// [`UserServers::fresh`], else [`UserServers::refresh`].
    pub async fn list(
        &self,
        cancel: &CancellationToken,
        provider: &dyn Locator,
        command: &dyn ListCommand,
        environ: Env,
        dir: &Path,
    ) -> Result<Vec<UserServer>, AgentError> {
        match self.fresh(dir) {
            Some(servers) => Ok(servers),
            None => self.refresh(cancel, provider, command, environ, dir).await,
        }
    }

    /// Runs the CLI's list from `dir` through the login shell and keeps the result.
    pub async fn refresh(
        &self,
        cancel: &CancellationToken,
        provider: &dyn Locator,
        command: &dyn ListCommand,
        environ: Env,
        dir: &Path,
    ) -> Result<Vec<UserServer>, AgentError> {
        let listed = run_list(cancel, provider, command, environ, dir).await;
        match listed {
            Ok(servers) => {
                self.store(dir, servers.clone());
                Ok(servers)
            }
            Err(error) => self.failed(dir).ok_or(error),
        }
    }
}

async fn run_list(
    cancel: &CancellationToken,
    provider: &dyn Locator,
    command: &dyn ListCommand,
    environ: Env,
    dir: &Path,
) -> Result<Vec<UserServer>, AgentError> {
    let failed = |why: Option<String>| {
        let mut text = format!("could not list your {} MCP servers", command.label());
        if let Some(why) = why {
            text = format!("{text}: {why}");
        }
        AgentError::failed(text)
    };
    if provider.locate(cancel, "").await.is_err() {
        return Err(failed(None));
    }
    let env = command.env(environ);
    let out = capture_script(cancel, command.script(), Some(dir), &env, LIST_TIMEOUT)
        .await
        .map_err(|error| failed(Some(error.to_string())))?;
    command
        .parse(&out)
        .ok_or_else(|| failed(Some("unrecognised output".to_owned())))
}

#[cfg(test)]
mod tests;
