//! The files of one launch, their removal and the sweep.

use std::collections::HashMap;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use kira_base::sync::lock;
use kira_config::{RefKind, Resolver, SecretError};
use kira_files::{Perm, Service, WriteOptions};
use kira_process::run::env_value;
use kira_svc_agents::hermetic::ISOLATION_GLOB;
use kira_svc_agents::provider::{AppConfig, LaunchKind, NativeConfig, Provider};
use kira_wire::Secret;
use tokio_util::sync::CancellationToken;

use crate::error::SettingsError;
use crate::model::Settings;
use crate::secrets::{NAMESPACE, Opened, SecretStoreError, referenced, strings};
use crate::store::Store;

pub struct Launch {
    pub provider: Arc<dyn Provider>,
    pub kind: LaunchKind,
    /// Kira's own folder with mode 0700 for run files.
    pub dir: PathBuf,
    /// Names the launch's files.
    pub stem: String,
}

/// The files of one launch, removed when this is dropped.
pub(crate) struct RunFiles(Mutex<Vec<PathBuf>>);

impl RunFiles {
    /// Safe to call twice.
    pub(crate) fn remove(&self) {
        for path in std::mem::take(&mut *lock(&self.0)) {
            if let Err(error) = Service::host().remove(&path) {
                tracing::warn!(scope = "agentcfg", err = %error, "agent settings: remove run file");
            }
        }
    }
}

impl Drop for RunFiles {
    fn drop(&mut self) {
        self.remove();
    }
}

/// What a launch gets. Dropping it removes the run's files. No `Debug`: never log it.
#[derive(Default)]
pub struct Prepared {
    /// `None`: the launch takes no settings.
    pub app: Option<AppConfig>,
    /// The secret values that went in, for a masker.
    pub secrets: Vec<Secret>,
    _files: Option<Arc<RunFiles>>,
}

/// The references of one launch: its variables, and the secrets, opened once when the settings
/// name one.
pub(crate) struct Resolution<'a> {
    store: &'a Store,
    env: HashMap<String, String>,
    opened: Option<Result<Opened, SecretStoreError>>,
    used: Mutex<Vec<Secret>>,
}

impl Resolution<'_> {
    fn secret(&self, name: &str) -> Result<String, SecretError> {
        let opened = match &self.opened {
            Some(Ok(opened)) => opened,
            Some(Err(error)) => return Err(SecretError::Failed(error.to_string())),
            None => return Err(SecretError::Missing),
        };
        if let Some(why) = opened.unreadable.get(name) {
            return Err(SecretError::Failed(format!(
                "the saved value cannot be read, set it again: {why}"
            )));
        }
        opened
            .values
            .get(name)
            .map(|value| value.0.clone())
            .ok_or(SecretError::Missing)
    }

    pub(crate) fn text(&self, text: &str) -> Result<String, String> {
        let env = |name: &str| {
            self.env.get(name).cloned().or_else(|| {
                env_value(&self.store.environ, name)
                    .and_then(OsStr::to_str)
                    .map(str::to_owned)
            })
        };
        let secrets = |_: &str, name: &str| self.secret(name);
        let resolver = Resolver {
            env: &env,
            secrets: Some(&secrets),
            namespace: NAMESPACE,
        };
        let (out, used) = resolver.resolve(text).map_err(|error| error.to_string())?;
        let mut kept = lock(&self.used);
        for one in used {
            if !kept.iter().any(|secret| secret.0 == one.value) {
                kept.push(Secret(one.value));
            }
        }
        Ok(out)
    }

    pub(crate) fn into_used(self) -> Vec<Secret> {
        std::mem::take(&mut *lock(&self.used))
    }
}

impl Store {
    /// The resolver of one launch. A variable the shell was not asked for yet is probed now.
    pub(crate) async fn resolution(
        &self,
        cancel: &CancellationToken,
        settings: &Settings,
    ) -> Resolution<'_> {
        let texts = strings(settings);
        let wanted = referenced(texts.iter().map(String::as_str), RefKind::Env);
        let mut probed = self.probed.lock().await;
        let names: Vec<&str> = wanted
            .iter()
            .filter(|name| !probed.asked.contains(*name))
            .map(String::as_str)
            .collect();
        if !names.is_empty() {
            match self.shell.probe(cancel, &names).await {
                Ok(found) => {
                    let found = found
                        .into_iter()
                        .filter_map(|(name, value)| Some((name, value.into_string().ok()?)));
                    probed.values.extend(found);
                }
                Err(error) if !probed.warned => {
                    probed.warned = true;
                    tracing::warn!(
                        scope = "agentcfg",
                        err = %error,
                        "agent settings: login shell probe failed, using the process environment"
                    );
                }
                Err(_) => {}
            }
            if !cancel.is_cancelled() {
                probed
                    .asked
                    .extend(names.iter().map(|name| (*name).to_owned()));
            }
        }
        let secrets = referenced(texts.iter().map(String::as_str), RefKind::Secret);
        let opened = match &self.secrets {
            Some(store) if !secrets.is_empty() => Some(store.open_for_launch().await),
            _ => None,
        };
        Resolution {
            store: self,
            env: probed.values.clone(),
            opened,
            used: Mutex::default(),
        }
    }

    /// Resolves a launch's settings and writes the provider's files with mode 0600. Any error
    /// leaves no file, so no launch starts with a secret missing.
    pub async fn prepare(
        &self,
        cancel: &CancellationToken,
        launch: &Launch,
    ) -> Result<Prepared, SettingsError> {
        let hermetic = self.hermetic.as_ref().is_some_and(|hermetic| hermetic());
        let settings = self.settings();
        if settings.is_none() && !hermetic {
            return Ok(Prepared::default());
        }
        let settings = settings.unwrap_or_default();
        let provider = launch.provider.as_ref();
        let Some(host) = provider.settings_host() else {
            if lock(&self.unsupported).insert(provider.id()) {
                tracing::warn!(
                    scope = "agentcfg",
                    provider = provider.id(),
                    "agent settings: provider takes none"
                );
            }
            return Ok(Prepared::default());
        };
        let resolution = self.resolution(cancel, &settings).await;
        let mut input = settings
            .agent_settings(provider.id(), &|text| resolution.text(text))
            .map_err(SettingsError::launch)?;
        input.hermetic = hermetic;
        let config = host
            .render_settings(&input, launch.kind)
            .map_err(SettingsError::launch)?;
        if config.files.is_empty() && config.env.is_empty() {
            return Ok(Prepared::default());
        }
        let (app, files) = self.write_files(launch, config)?;
        Ok(Prepared {
            app: Some(app),
            secrets: resolution.into_used(),
            _files: Some(files),
        })
    }

    /// Writes each file that is not inline into the launch's folder; an error removes what it
    /// wrote.
    pub(crate) fn write_files(
        &self,
        launch: &Launch,
        config: NativeConfig,
    ) -> Result<(AppConfig, Arc<RunFiles>), SettingsError> {
        let files = Arc::new(RunFiles(Mutex::default()));
        {
            let mut runs = lock(&self.runs);
            runs.retain(|run| run.strong_count() > 0);
            runs.push(Arc::downgrade(&files));
        }
        let mut app = AppConfig {
            env: config.env,
            ..AppConfig::default()
        };
        let owner_only = WriteOptions {
            mode: Some(0o600),
            perm: Perm::Static,
            ..WriteOptions::default()
        };
        for file in config.files {
            if file.inline {
                app.inline.insert(file.role, file.data);
                continue;
            }
            let extension = Path::new(&file.name)
                .extension()
                .map(|ext| format!(".{}", ext.to_string_lossy()))
                .unwrap_or_default();
            let name = format!("{}-app.{}{extension}", launch.stem, file.role);
            let path = launch.dir.join(name);
            let private = Service::host_private();
            private.mkdir_all(&launch.dir).map_err(|error| {
                SettingsError::Launch(format!(
                    "agent settings: create {}: {error}",
                    launch.dir.display()
                ))
            })?;
            private
                .write(&path, &file.data, &owner_only)
                .map_err(SettingsError::launch)?;
            lock(&files.0).push(path.clone());
            app.files.insert(file.role, path);
        }
        Ok((app, files))
    }

    /// Removes the files of every launch still open, at a quit with agents running.
    pub fn close(&self) {
        let runs = std::mem::take(&mut *lock(&self.runs));
        for run in runs.into_iter().filter_map(|run| run.upgrade()) {
            run.remove();
        }
    }

    /// Removes the run files and isolation folders a crash left; call it before any launch.
    pub fn sweep(&self, dirs: &[&Path]) -> Result<(), SettingsError> {
        let host = Service::host();
        let mut errors = Vec::new();
        for dir in dirs {
            for (pattern, tree) in [(ISOLATION_GLOB, true), ("*-app.*.json", false)] {
                match host.glob(&dir.join(pattern).to_string_lossy()) {
                    Ok(found) => errors.extend(found.iter().filter_map(|path| {
                        let removed = if tree {
                            host.remove_all(path)
                        } else {
                            host.remove(path)
                        };
                        removed.err().map(|error| error.to_string())
                    })),
                    Err(error) => errors.push(error.to_string()),
                }
            }
        }
        match errors.is_empty() {
            true => Ok(()),
            false => Err(SettingsError::Failed(errors.join("\n"))),
        }
    }
}
