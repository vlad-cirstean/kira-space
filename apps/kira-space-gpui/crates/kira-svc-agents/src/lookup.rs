//! Where an agent CLI is installed: an absolute path, then `PATH` and fixed places, then the login
//! shell, since a launch runs through it and a desktop app's `PATH` differs.

use std::collections::HashMap;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::future::BoxFuture;
use kira_base::sync::lock;
use kira_process::locate::{Located, is_executable, locate};
use kira_process::run::{self, Env, Group, Kill, Options, Sink, Stdin, env_value};
use kira_process::shell;
use tokio_util::sync::CancellationToken;

use crate::error::AgentError;

const SHELL_TIMEOUT: Duration = Duration::from_secs(5);
const SHELL_GRACE: Duration = Duration::from_secs(1);
const SHELL_MAX_OUT: usize = 1 << 20;

/// The environment the providers read and hand to their children, asked at each use.
pub type Environ = Arc<dyn Fn() -> Env + Send + Sync>;

/// This process's environment.
pub fn process_environ() -> Environ {
    Arc::new(kira_process::own_env)
}

/// The user's home folder; `None` when unknown.
pub fn home(env: &Env) -> Option<PathBuf> {
    env_value(env, "HOME")
        .filter(|home| !home.is_empty())
        .map(PathBuf::from)
}

/// `env` without the variables named in `names`.
/// One agent CLI of a provider: where to look for it.
#[derive(Clone)]
pub struct Cli {
    lookup: Arc<Lookup>,
    system_paths: Vec<PathBuf>,
    spec: fn(&Env, &[PathBuf]) -> CliSpec<'static>,
}

impl Cli {
    pub fn new(
        lookup: Arc<Lookup>,
        system_paths: Vec<PathBuf>,
        spec: fn(&Env, &[PathBuf]) -> CliSpec<'static>,
    ) -> Self {
        Self {
            lookup,
            system_paths,
            spec,
        }
    }

    pub fn environ(&self) -> Env {
        self.lookup.environ()
    }

    /// Without the login shell, resolved at each call.
    pub fn find(&self) -> Located {
        self.lookup
            .find(&(self.spec)(&self.environ(), &self.system_paths))
    }

    pub async fn require(
        &self,
        cancel: &CancellationToken,
        bin: &str,
    ) -> Result<PathBuf, AgentError> {
        let spec = (self.spec)(&self.environ(), &self.system_paths);
        self.lookup.require(cancel, &spec, bin).await
    }

    /// [`Cli::require`] for the program a run names.
    pub async fn require_run(
        &self,
        cancel: &CancellationToken,
        bin: Option<&Path>,
    ) -> Result<PathBuf, AgentError> {
        let bin = bin.map(Path::to_string_lossy).unwrap_or_default();
        self.require(cancel, &bin).await
    }
}

pub fn drop_env(mut env: Env, names: &[&str]) -> Env {
    env.retain(|(name, _)| !names.iter().any(|drop| name == drop));
    env
}

pub struct CliSpec<'a> {
    /// The command.
    pub name: &'a str,
    /// The product a user installs, named when it is missing.
    pub product: &'a str,
    /// The absolute paths probed after `PATH`.
    pub candidates: Vec<PathBuf>,
}

/// The shell step of a lookup.
pub trait ShellLookup: Send + Sync {
    /// What `command -v name` prints under `shell` as a login, interactive shell.
    fn command_v<'a>(
        &'a self,
        cancel: &'a CancellationToken,
        shell: &'a Path,
        env: Env,
        name: &'a str,
    ) -> BoxFuture<'a, Vec<u8>>;
}

pub struct LoginShell;

impl ShellLookup for LoginShell {
    fn command_v<'a>(
        &'a self,
        cancel: &'a CancellationToken,
        shell: &'a Path,
        env: Env,
        name: &'a str,
    ) -> BoxFuture<'a, Vec<u8>> {
        Box::pin(async move {
            let mut argv = shell::argv(shell, true, &format!("command -v {name}"));
            argv.insert(2, OsString::from("-i"));
            let mut out = Vec::new();
            let mut keep = |bytes: &[u8]| {
                let room = SHELL_MAX_OUT.saturating_sub(out.len());
                out.extend_from_slice(&bytes[..bytes.len().min(room)]);
            };
            let options = Options {
                dir: None,
                env,
                // An interactive shell never grabs a terminal, and it ignores SIGTERM.
                group: Group::Session,
                stdin: Stdin::Null,
                stdout: Sink::Each(&mut keep),
                stderr: Sink::Null,
                timeout: Some(SHELL_TIMEOUT),
                grace: SHELL_GRACE,
                kill: Kill::Now,
                on_start: None,
            };
            // A failed shell can still have printed the path, so its end does not matter.
            if let Err(error) = run::run(cancel, &argv, options).await {
                tracing::debug!(scope = "harness", err = %error, "login shell lookup did not start");
            }
            out
        })
    }
}

#[derive(PartialEq, Eq, Hash)]
struct Key {
    name: String,
    path: Option<OsString>,
    shell: Option<OsString>,
    candidates: Vec<PathBuf>,
}

/// The lookup of every agent CLI. It keeps the login-shell hits only, so a program installed
/// earlier on `PATH` wins at once, and a retry after an install works.
pub struct Lookup {
    environ: Environ,
    shell: Arc<dyn ShellLookup>,
    kept: Mutex<HashMap<Key, (PathBuf, String)>>,
}

impl Lookup {
    pub fn new(environ: Environ, shell: Arc<dyn ShellLookup>) -> Self {
        Self {
            environ,
            shell,
            kept: Mutex::default(),
        }
    }

    pub fn environ(&self) -> Env {
        (self.environ)()
    }

    /// `PATH`, then the candidates; without the login shell.
    pub fn find(&self, spec: &CliSpec<'_>) -> Located {
        locate(
            spec.name,
            env_value(&self.environ(), "PATH"),
            &spec.candidates,
        )
    }

    /// The CLI as a launch finds it. An absolute `bin` is tried alone.
    pub async fn resolve(
        &self,
        cancel: &CancellationToken,
        spec: &CliSpec<'_>,
        bin: &str,
    ) -> Located {
        if Path::new(bin).is_absolute() {
            return Located {
                path: Some(PathBuf::from(bin)).filter(|path| is_executable(path)),
                probed: vec![bin.to_owned()],
            };
        }
        let env = self.environ();
        let path = env_value(&env, "PATH");
        let mut found = locate(spec.name, path, &spec.candidates);
        if found.path.is_some() {
            return found;
        }
        let key = Key {
            name: spec.name.to_owned(),
            path: path.map(OsStr::to_os_string),
            shell: env_value(&env, "SHELL").map(OsStr::to_os_string),
            candidates: spec.candidates.clone(),
        };
        let kept = lock(&self.kept).get(&key).cloned();
        if let Some((path, probe)) = kept {
            if is_executable(&path) {
                found.probed.push(probe);
                found.path = Some(path);
                return found;
            }
            lock(&self.kept).remove(&key);
        }
        let Some(shell) = env_value(&env, "SHELL")
            .map(PathBuf::from)
            .filter(|shell| shell.is_absolute() && is_executable(shell))
        else {
            return found;
        };
        let probe = format!("{} (in {} login shell)", spec.name, shell.display());
        found.probed.push(probe.clone());
        let out = self.shell.command_v(cancel, &shell, env, spec.name).await;
        found.path = String::from_utf8_lossy(&out)
            .lines()
            .rev()
            .map(|line| PathBuf::from(line.trim()))
            .find(|path| path.is_absolute() && is_executable(path));
        if let Some(path) = &found.path {
            lock(&self.kept).insert(key, (path.clone(), probe));
        }
        found
    }

    /// [`Lookup::resolve`], with the failure a user reads when there is no CLI.
    pub async fn require(
        &self,
        cancel: &CancellationToken,
        spec: &CliSpec<'_>,
        bin: &str,
    ) -> Result<PathBuf, AgentError> {
        let found = self.resolve(cancel, spec, bin).await;
        found
            .path
            .ok_or_else(|| AgentError::cli_missing(spec.product, &found.probed))
    }
}

#[cfg(test)]
mod tests;
