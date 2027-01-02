//! What keeps a launch away from the user's own config: a config home that links every entry of
//! the user's one but OpenCode's. With it the user's `model`, `mcp` and `plugin` drop, a project's
//! stay. Sign-in and sessions live in the data folder, which the redirect leaves alone.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use futures_util::future::BoxFuture;
use kira_base::clock::Clock;
use kira_files::{Kind, Service};
use kira_process::probe::Cache;
use kira_process::run::{Env, env_value};
use kira_process::user_env::probe_env;
use tokio_util::sync::CancellationToken;

use crate::error::AgentError;
use crate::headless::{SandboxExec, env_words};
use crate::lookup;
use crate::opencode::facts::{HOOK_CONFIG_DIR_ENV, LAYER_ENV};

const XDG_CONFIG_HOME: &str = "XDG_CONFIG_HOME";
/// The config entry that stays out of the redirected home.
const OWN_ENTRY: &str = "opencode";

/// Makes symbolic links; `kira-files` owns file access.
pub trait Links: Send + Sync {
    fn link(&self, target: &Path, link: &Path) -> Result<(), String>;
}

/// `XDG_CONFIG_HOME` as the login shell exports it, which an app started from the desktop lacks.
pub trait Profile: Send + Sync {
    /// `None`: the shell gave no answer. Empty: it sets none.
    fn config_home<'a>(&'a self, cancel: &'a CancellationToken) -> BoxFuture<'a, Option<OsString>>;
}

/// Makes no link and answers that the shell sets no profile: for a test that only needs a provider.
pub struct Inert;

impl Links for Inert {
    fn link(&self, _: &Path, _: &Path) -> Result<(), String> {
        Ok(())
    }
}

impl Profile for Inert {
    fn config_home<'a>(&'a self, _: &'a CancellationToken) -> BoxFuture<'a, Option<OsString>> {
        Box::pin(async { Some(OsString::new()) })
    }
}

pub struct LoginProfile;

impl Profile for LoginProfile {
    fn config_home<'a>(&'a self, cancel: &'a CancellationToken) -> BoxFuture<'a, Option<OsString>> {
        Box::pin(async move {
            let mut values = probe_env(cancel, &[XDG_CONFIG_HOME]).await.ok()?;
            Some(values.remove(XDG_CONFIG_HOME).unwrap_or_default())
        })
    }
}

/// Builds the redirected config home.
pub(super) struct Redirect {
    links: Arc<dyn Links>,
    profile: Arc<dyn Profile>,
    /// The shell's answer by this process's own value; a failure is asked again.
    asked: Cache<Option<OsString>>,
}

impl Redirect {
    pub(super) fn new(
        clock: Arc<dyn Clock>,
        links: Arc<dyn Links>,
        profile: Arc<dyn Profile>,
    ) -> Self {
        Self {
            links,
            profile,
            asked: Cache::new(clock, |value: &Option<OsString>| match value {
                Some(_) => Duration::MAX,
                None => Duration::ZERO,
            }),
        }
    }

    /// The user's config home: as `environ` names it, as the login shell does, or `~/.config`.
    async fn real_home(
        &self,
        cancel: &CancellationToken,
        environ: &Env,
        own: &Env,
    ) -> Result<PathBuf, AgentError> {
        if let Some(home) = env_value(environ, XDG_CONFIG_HOME).filter(|home| !home.is_empty()) {
            return Ok(PathBuf::from(home));
        }
        let key = env_value(own, XDG_CONFIG_HOME).unwrap_or_default();
        let asked = self
            .asked
            .get(cancel, &key.to_string_lossy(), || {
                self.profile.config_home(cancel)
            })
            .await;
        if let Some(home) = asked.filter(|home| !home.is_empty()) {
            return Ok(PathBuf::from(home));
        }
        lookup::home(own)
            .map(|home| home.join(".config"))
            .ok_or_else(|| AgentError::failed("opencode: the home folder is unknown"))
    }

    /// Fills `dir` and answers the config home inside it.
    pub(super) async fn fill(
        &self,
        cancel: &CancellationToken,
        dir: &Path,
        environ: &Env,
        own: &Env,
    ) -> Result<PathBuf, AgentError> {
        let failed = |error: String| AgentError::failed(format!("opencode: config home: {error}"));
        let real = self.real_home(cancel, environ, own).await?;
        let target = config_home(dir);
        Service::host_private()
            .mkdir_all(&target)
            .map_err(|error| failed(error.to_string()))?;
        let entries = match Service::host().read_dir(&real) {
            Ok(entries) => entries,
            Err(error) if error.kind() == Kind::NotFound => return Ok(target),
            Err(error) => return Err(failed(error.to_string())),
        };
        for entry in entries.iter().filter(|entry| entry.name != OWN_ENTRY) {
            self.links
                .link(&real.join(&entry.name), &target.join(&entry.name))
                .map_err(&failed)?;
        }
        Ok(target)
    }
}

/// The redirected config home inside an isolation folder.
pub(super) fn config_home(dir: &Path) -> PathBuf {
    dir.join("xdg")
}

/// The `env` words placed after the login profile, so a profile export cannot undo them.
#[derive(Default)]
pub(super) struct EnvWords {
    pub set: Vec<(String, String)>,
    pub unset: Vec<String>,
}

impl EnvWords {
    /// Unsets the layer variables a profile export could bring config back with, but those the
    /// launch sets itself.
    pub(super) fn unset_layers(&mut self, own: &[&str]) {
        self.unset = LAYER_ENV
            .iter()
            .filter(|name| **name != HOOK_CONFIG_DIR_ENV && !own.contains(name))
            .map(|name| (*name).to_owned())
            .collect();
    }

    pub(super) fn set(&mut self, name: &str, value: impl Into<String>) {
        self.set.push((name.to_owned(), value.into()));
    }

    /// The words in front of the command: the sandbox's own changes first, then these. Empty when
    /// there is neither.
    pub(super) fn wrap(mut self, sandbox: Option<&SandboxExec>) -> Vec<String> {
        match sandbox {
            Some(sandbox) => {
                let mut exec = sandbox.clone();
                exec.unset.append(&mut self.unset);
                exec.env.append(&mut self.set);
                exec.words()
            }
            None if self.set.is_empty() && self.unset.is_empty() => Vec::new(),
            None => env_words(&self.unset, &self.set),
        }
    }
}
