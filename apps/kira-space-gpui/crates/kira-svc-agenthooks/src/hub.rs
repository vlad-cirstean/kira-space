//! The endpoints of every provider: start, stop, status and launch.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use futures_util::future::join_all;
use kira_files::Service;
use kira_process::locate::look_path;
use kira_svc_agents::error::AgentError;
use kira_svc_agents::hooks::{HookFile, HookHost, HookLaunch, HookPaths};
use kira_svc_agents::provider::Provider;
use kira_svc_agents::registry::Registry;
use tokio_util::sync::{CancellationToken, DropGuard};

use crate::delivery::{Answerer, Delivery, Events, Usage};
use crate::endpoint::{self, Endpoint, Server};

pub struct Options {
    pub providers: Arc<Registry>,
    /// Holds the files of the providers whose agents read them after the app is gone, each in a
    /// folder named by its id. `None` keeps them beside the socket, which goes with the app.
    pub dir: Option<PathBuf>,
    /// The `PATH` that `curl` is looked up in.
    pub path: Option<OsString>,
    /// Whether the status line reports usage, asked at each launch.
    pub status_line: Arc<dyn Fn() -> bool + Send + Sync>,
    pub answerer: Arc<dyn Answerer>,
    pub events: Arc<dyn Events>,
    pub usage: Arc<dyn Usage>,
}

/// One launch to compose.
pub struct Launch<'a> {
    pub provider: &'a str,
    pub terminal_id: &'a str,
    pub command: &'a str,
    /// The settings file Kira already wrote for the launch.
    pub config: Option<&'a Path>,
    /// Folders granted through the settings the hooks go into.
    pub add_dirs: &'a [PathBuf],
}

/// A composed launch. No `Debug`: the environment holds the terminal's token.
pub struct Launched {
    pub command: String,
    pub env: Vec<(String, String)>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Status {
    pub running: bool,
    pub settings_path: PathBuf,
}

pub struct Hub {
    providers: Arc<Registry>,
    status_line: Arc<dyn Fn() -> bool + Send + Sync>,
    endpoints: BTreeMap<&'static str, Endpoint>,
    delivery: Arc<Delivery>,
    stop: CancellationToken,
    /// Cancelled once every listener is closed and its requests ended.
    served: CancellationToken,
    _stop: DropGuard,
}

fn host(provider: &Arc<dyn Provider>) -> Result<&dyn HookHost, AgentError> {
    provider
        .hook_host()
        .ok_or_else(|| AgentError::missing_role(provider.label(), "hooks"))
}

impl Hub {
    /// Binds every provider's socket and writes its files, and gives the future that serves them
    /// and runs the event handlers. One provider's failure leaves the others running: its sessions
    /// report no activity.
    pub fn start(options: Options) -> (Self, impl Future<Output = ()> + Send) {
        let (delivery, lanes) = Delivery::new(
            Arc::clone(&options.providers),
            options.answerer,
            options.events,
            options.usage,
        );
        let delivery = Arc::new(delivery);
        let curl = look_path("curl", options.path.as_deref());
        let stop = CancellationToken::new();
        let served = CancellationToken::new();
        let mut endpoints = BTreeMap::new();
        let mut servers = Vec::new();
        for id in options.providers.ids() {
            let Some(provider) = options.providers.get(id) else {
                continue;
            };
            let Some(host) = provider.hook_host() else {
                continue;
            };
            match endpoint::open(id, host, options.dir.as_deref(), curl.clone()) {
                Ok((endpoint, listener)) => {
                    let server = Server {
                        provider: id,
                        body_limit: host.body_limit(),
                        tokens: endpoint.tokens.clone(),
                        delivery: Arc::clone(&delivery),
                    };
                    servers.push(server.serve(listener, stop.clone()));
                    endpoints.insert(id, endpoint);
                }
                Err(error) => {
                    tracing::warn!(scope = "ade", provider = id, err = %error.message, "agent hooks: not started");
                }
            }
        }
        let ended = served.clone().drop_guard();
        let driver = async move {
            let listeners = async {
                let _ended = ended;
                join_all(servers).await;
            };
            tokio::join!(lanes, listeners);
        };
        let hub = Self {
            providers: options.providers,
            status_line: options.status_line,
            endpoints,
            delivery,
            _stop: stop.clone().drop_guard(),
            stop,
            served,
        };
        (hub, driver)
    }

    /// Where a runner's relayed events go: the same path as those of the local sockets.
    pub fn delivery(&self) -> Arc<Delivery> {
        Arc::clone(&self.delivery)
    }

    pub fn status(&self, provider: &str) -> Status {
        let Some(endpoint) = self.endpoints.get(provider) else {
            return Status::default();
        };
        let name = self
            .providers
            .get(provider)
            .and_then(|found| found.hook_host().map(HookHost::settings_file));
        Status {
            running: !self.stop.is_cancelled(),
            settings_path: name.map_or_else(PathBuf::new, |name| endpoint.paths.dir.join(name)),
        }
    }

    /// The command and environment of a launch with its hooks. Without a listener the launch is
    /// unchanged, and the folders are not granted: a grant on the command line would bring back the
    /// CLI's trust dialog.
    pub fn compose(&self, launch: &Launch<'_>) -> Result<Launched, AgentError> {
        let Some(endpoint) = self.endpoints.get(launch.provider) else {
            if !launch.add_dirs.is_empty() {
                tracing::warn!(scope = "ade", provider = launch.provider, dirs = ?launch.add_dirs, "agent hooks: folders not granted");
            }
            return Ok(Launched {
                command: launch.command.to_owned(),
                env: Vec::new(),
            });
        };
        let provider = self
            .providers
            .get(launch.provider)
            .ok_or_else(|| AgentError::failed("agent hooks: unknown provider"))?;
        let host = host(&provider)?;
        let config = match launch.config {
            Some(path) if host.merges_config() => {
                let (bytes, _) = Service::host().read(path, 0).map_err(|error| {
                    AgentError::failed(format!("agent hooks: read settings: {error}"))
                })?;
                Some((path, bytes))
            }
            _ => None,
        };
        let mut wanted = HookLaunch {
            terminal_id: launch.terminal_id.to_owned(),
            token: endpoint.tokens.token_for(launch.terminal_id),
            command: launch.command.to_owned(),
            add_dirs: launch.add_dirs.to_vec(),
            status_line: (self.status_line)(),
            config: config.as_ref().map(|(_, bytes)| bytes.clone()),
        };
        let mut composed = host.compose(&wanted, &endpoint.paths)?;
        if let Err(error) = write_launch(&endpoint.paths, &composed.files) {
            tracing::warn!(scope = "ade", terminal = launch.terminal_id, dirs = ?launch.add_dirs, err = %error.message, "agent hooks: terminal settings; status line and folders not applied");
            wanted.status_line = false;
            wanted.add_dirs.clear();
            composed = host.compose(&wanted, &endpoint.paths)?;
        }
        if let (Some((path, _)), Some(merged)) = (config, &composed.config) {
            write_settings(path, merged)?;
        }
        Ok(Launched {
            command: composed.command,
            env: composed.env,
        })
    }

    /// Removes the launch files of every terminal not in `keep`, so a folder that outlives the app
    /// holds those of live agents only.
    pub fn prune_settings(&self, keep: &[String]) {
        for (id, endpoint) in &self.endpoints {
            let Some(provider) = self.providers.get(id) else {
                continue;
            };
            let Some(host) = provider.hook_host() else {
                continue;
            };
            let Ok(entries) = Service::host().read_dir(&endpoint.paths.dir) else {
                continue;
            };
            for entry in entries {
                let stale = entry
                    .name
                    .to_str()
                    .is_some_and(|name| host.is_stale(name, keep));
                if stale
                    && Service::host()
                        .remove(&endpoint.paths.dir.join(&entry.name))
                        .is_err()
                {
                    tracing::debug!(
                        scope = "ade",
                        provider = id,
                        "agent hooks: stale settings kept"
                    );
                }
            }
        }
    }

    /// Returns once every event queued before the call is handled.
    pub async fn flush(&self) {
        self.delivery.flush().await;
    }

    /// Closes the listeners, then drains the lanes: nothing is delivered after it returns. The
    /// driver of [`Hub::start`] has to be running.
    pub async fn close(&self) {
        self.stop.cancel();
        self.served.cancelled().await;
        self.delivery.close().await;
    }
}

fn write_launch(paths: &HookPaths, files: &[HookFile]) -> Result<(), AgentError> {
    files
        .iter()
        .try_for_each(|file| endpoint::write(&paths.dir, file))
}

/// The settings file of a launch, rewritten with the hooks in it; only its owner reads it.
fn write_settings(path: &Path, data: &[u8]) -> Result<(), AgentError> {
    let dir = path.parent().unwrap_or(Path::new("/"));
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| AgentError::failed("agent hooks: the settings path is not text"))?;
    endpoint::write(
        dir,
        &HookFile {
            name: name.to_owned(),
            mode: 0o600,
            data: data.to_vec(),
        },
    )
}
