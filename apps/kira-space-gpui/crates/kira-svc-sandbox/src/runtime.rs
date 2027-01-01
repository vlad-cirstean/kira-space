//! What the sandboxed agent and its tools need from this machine.

use std::collections::HashMap;
use std::ffi::OsString;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use kira_base::sync::lock;
use kira_files::Service;
use kira_process::run::{Env, env_value};
use kira_process::tool;
use kira_svc_agents::provider::Provider;
use kira_svc_agents::sandbox::{SandboxNeeds, Sandboxed};
use tokio_util::sync::CancellationToken;

use crate::policy::{append_unique, clean_text, join};

#[derive(Clone, Default)]
pub struct Runtime {
    pub home: String,
    /// What the agent itself needs; `provider` answers the rest of the sandbox questions.
    pub agent: SandboxNeeds,
    pub provider: Option<Arc<dyn Sandboxed>>,
    /// Read only toolchain trees under the home, taken from the login shell's `PATH`.
    pub path_prefixes: Vec<String>,
    /// macOS's per-user temp and cache folders: frameworks write there whatever `TMPDIR` says.
    pub user_temp: String,
    pub user_cache: String,
    pub ssh_auth_sock: String,
}

const DISCOVER_LIMIT: Duration = Duration::from_secs(20);
const SHELL_LIMIT: Duration = Duration::from_secs(5);
const GETCONF_LIMIT: Duration = Duration::from_secs(2);
const GETCONF: &str = "/usr/bin/getconf";

/// Finds each provider's [`Runtime`] once. Only a complete answer is kept, so one failed probe
/// does not shrink the set for the rest of the session.
#[derive(Default)]
pub struct Discovery {
    found: Mutex<HashMap<&'static str, Runtime>>,
}

impl Discovery {
    /// A dropped call keeps nothing.
    pub async fn discover(
        &self,
        environ: &Env,
        provider: Option<&Arc<dyn Provider>>,
        bin: &str,
    ) -> Runtime {
        let id = provider.map_or("", |provider| provider.id());
        if let Some(found) = lock(&self.found).get(id) {
            return found.clone();
        }
        let cancel = CancellationToken::new();
        // The limit cancels every probe; each then answers with what it has.
        let limit = cancel.clone();
        let probing = probe(&cancel, environ, provider, bin);
        tokio::pin!(probing);
        let (runtime, complete) = match tokio::time::timeout(DISCOVER_LIMIT, &mut probing).await {
            Ok(answer) => answer,
            Err(_) => {
                limit.cancel();
                let (runtime, _) = probing.await;
                (runtime, false)
            }
        };
        if complete {
            lock(&self.found).insert(id, runtime.clone());
        }
        runtime
    }
}

async fn probe(
    cancel: &CancellationToken,
    environ: &Env,
    provider: Option<&Arc<dyn Provider>>,
    bin: &str,
) -> (Runtime, bool) {
    let var = |name: &str| {
        env_value(environ, name)
            .and_then(|value| value.to_str())
            .unwrap_or_default()
            .to_owned()
    };
    let mut runtime = Runtime {
        ssh_auth_sock: var("SSH_AUTH_SOCK"),
        ..Runtime::default()
    };
    let home = var("HOME");
    if home.is_empty() {
        tracing::warn!(scope = "agentsandbox", "sandbox: no home dir");
    } else {
        runtime.home = real_path(&home);
    }
    if let Some(provider) = provider {
        let resolved = match provider.locate(cancel, bin).await {
            Ok(path) => Some(match Service::host().resolve(&path) {
                Ok(real) => real,
                Err(_) => path,
            }),
            Err(error) => {
                tracing::warn!(
                    scope = "agentsandbox",
                    agent = provider.id(),
                    err = %error,
                    "sandbox: agent not resolved"
                );
                None
            }
        };
        runtime.agent = provider.sandbox_needs(Path::new(&runtime.home), resolved.as_deref());
        let sandboxed: Arc<dyn Sandboxed> = Arc::clone(provider) as _;
        runtime.provider = Some(sandboxed);
    }
    let shell_probe = shell_path_prefixes(cancel, environ, &runtime.home).await;
    let path_ok = shell_probe.is_some();
    runtime.path_prefixes = shell_probe.unwrap_or_default();
    runtime.user_temp = getconf(cancel, "DARWIN_USER_TEMP_DIR").await;
    runtime.user_cache = getconf(cancel, "DARWIN_USER_CACHE_DIR").await;
    let complete = (provider.is_none() || runtime.agent.install_prefix.is_some()) && path_ok;
    (runtime, complete)
}

/// `path` with links resolved, or as given when it cannot be.
fn real_path(path: &str) -> String {
    Service::host()
        .resolve(Path::new(path))
        .ok()
        .and_then(|real| real.to_str().map(str::to_owned))
        .unwrap_or_else(|| path.to_owned())
}

/// `None` when the probe ran and failed; nothing to probe is an empty answer.
async fn shell_path_prefixes(
    cancel: &CancellationToken,
    environ: &Env,
    home: &str,
) -> Option<Vec<String>> {
    let shell = env_value(environ, "SHELL").map(Path::new);
    let Some(shell) = shell.filter(|shell| shell.is_absolute() && !home.is_empty()) else {
        return Some(Vec::new());
    };
    let args: [OsString; 4] = ["-l", "-i", "-c", r#"printf %s "$PATH""#].map(OsString::from);
    let limit = cancel.child_token();
    let run = tool::run_io(&limit, shell, &args, None, Some(environ), &[]);
    tokio::pin!(run);
    let output = match tokio::time::timeout(SHELL_LIMIT, &mut run).await {
        Ok(output) => output,
        Err(_) => {
            limit.cancel();
            run.await
        }
    };
    if output.result.is_err() {
        // The error line of a shell may quote the user's profile, so it is not logged.
        tracing::warn!(
            scope = "agentsandbox",
            "sandbox: login shell PATH probe failed"
        );
        return None;
    }
    Some(path_prefixes(
        &String::from_utf8_lossy(&output.stdout),
        home,
    ))
}

/// Home folders that hold user data beside their bin folder (credentials, history, app state), so
/// a `PATH` entry in one grants the entry only.
const SHARED_HOME_DIRS: [&str; 3] = [".local", ".docker", ".config"];

/// Each `PATH` entry under the home as its parent (the toolchain root), or the entry itself when
/// the parent is the home or a shared home folder.
pub fn path_prefixes(path: &str, home: &str) -> Vec<String> {
    let mut out = Vec::new();
    for entry in path.trim().split(':') {
        if !entry.starts_with('/') {
            continue;
        }
        let entry = real_path(entry);
        if !entry.starts_with(&format!("{home}/")) {
            continue;
        }
        let parent = folder_of(&entry);
        let shared = parent == home || SHARED_HOME_DIRS.iter().any(|dir| parent == join(home, dir));
        let prefix = if shared { entry } else { parent };
        append_unique(&mut out, &[prefix]);
    }
    out
}

/// The folder of an absolute `entry`: what stands before its last slash, made clean. An entry
/// that ends in a slash is its own folder.
fn folder_of(entry: &str) -> String {
    let head = entry.rsplit_once('/').map_or("", |(head, _)| head);
    clean_text(&format!("{head}/"))
}

async fn getconf(cancel: &CancellationToken, name: &str) -> String {
    let limit = cancel.child_token();
    let args = [name];
    let run = tool::run_io(&limit, Path::new(GETCONF), &args, None, None, &[]);
    let Ok(output) = tokio::time::timeout(GETCONF_LIMIT, run).await else {
        return String::new();
    };
    if output.result.is_err() {
        return String::new();
    }
    let dir = String::from_utf8_lossy(&output.stdout);
    let dir = dir.trim().trim_end_matches('/');
    if dir.is_empty() {
        String::new()
    } else {
        real_path(dir)
    }
}
