//! The MCP servers a run can tick: the app's settings when hermetic, else the agent CLI's list.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use futures_util::future::BoxFuture;
use kira_svc_agents::error::AgentError;
use kira_svc_agents::mcp::url_host;
use kira_svc_agents::provider::{NativeConfig, NativeFile, Provider};
use kira_svc_agents::service::AgentsService;
use kira_wire::Secret;
use kira_wire::agentcfg::ServerList;
use kira_wire::harness::UserServer;
use tokio_util::sync::CancellationToken;

use crate::error::SettingsError;
use crate::model::{ServerDef, Settings};
use crate::prepare::{Launch, RunFiles};
use crate::store::{Hermetic, Store};

const AGENT_LABEL: &str = "Kira agent settings";
pub const SOURCE_APP: &str = "app";
pub const SOURCE_AGENT: &str = "agent";

/// The servers the agent's own CLI reports for a folder.
pub trait CliServers: Send + Sync {
    fn list<'a>(
        &'a self,
        cancel: &'a CancellationToken,
        provider: &'a dyn Provider,
        dir: &'a Path,
    ) -> BoxFuture<'a, Result<Vec<UserServer>, AgentError>>;

    /// A list that answers whether `want` exist, reused longer than [`CliServers::list`];
    /// `None`: not ready, and `wait` false never blocks.
    fn presence<'a>(
        &'a self,
        cancel: &'a CancellationToken,
        provider: &'a dyn Provider,
        dir: &'a Path,
        want: &'a [String],
        wait: bool,
    ) -> BoxFuture<'a, Result<Option<Vec<UserServer>>, AgentError>>;
}

/// The shared listings of the agents service.
impl CliServers for Arc<AgentsService> {
    fn list<'a>(
        &'a self,
        cancel: &'a CancellationToken,
        provider: &'a dyn Provider,
        dir: &'a Path,
    ) -> BoxFuture<'a, Result<Vec<UserServer>, AgentError>> {
        Box::pin(async move {
            let provider = self.selector().of(provider.id())?;
            self.user_servers(cancel, provider, dir).await
        })
    }

    fn presence<'a>(
        &'a self,
        cancel: &'a CancellationToken,
        provider: &'a dyn Provider,
        dir: &'a Path,
        want: &'a [String],
        wait: bool,
    ) -> BoxFuture<'a, Result<Option<Vec<UserServer>>, AgentError>> {
        Box::pin(async move {
            let provider = self.selector().of(provider.id())?;
            AgentsService::presence(self, cancel, provider, dir, want, wait).await
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Presence {
    /// The CLI's list is not ready.
    Unknown,
    All,
    /// The first ticked name the source lacks.
    Missing(String),
}

/// What a run passes for its ticked servers. Dropping it removes the file.
#[derive(Default)]
pub struct Ticked {
    /// The app's MCP file of a hermetic run.
    pub mcp_config: Option<PathBuf>,
    /// The names the CLI loads itself.
    pub user_mcp: Vec<String>,
    /// For the run's masker.
    pub secrets: Vec<Secret>,
    _files: Option<Arc<RunFiles>>,
}

pub struct ServerSource {
    /// `None`: the CLI's list only.
    pub store: Option<Arc<Store>>,
    /// `None` means on.
    pub hermetic: Option<Hermetic>,
    pub cli: Arc<dyn CliServers>,
}

/// A picker row: transport and target only, never arguments, variables or headers.
fn row(name: &str, def: &ServerDef) -> UserServer {
    let (transport, target) = if def.url.is_empty() {
        let command = Path::new(&def.command).file_name();
        let target = command.map(|name| name.to_string_lossy().into_owned());
        ("stdio", target.unwrap_or_default())
    } else {
        ("http", url_host(&def.url))
    };
    UserServer {
        name: name.to_owned(),
        transport: transport.to_owned(),
        target,
        status: String::new(),
    }
}

impl ServerSource {
    fn app(&self) -> Option<&Arc<Store>> {
        let on = self.hermetic.as_ref().is_none_or(|hermetic| hermetic());
        self.store.as_ref().filter(|_| on)
    }

    /// Every server of the last good settings, `enabled` ignored since a tick is explicit, or the
    /// CLI's list for `dir`.
    pub async fn list(
        &self,
        cancel: &CancellationToken,
        provider: &dyn Provider,
        dir: &Path,
    ) -> Result<ServerList, AgentError> {
        let (source, servers) = match self.app() {
            Some(store) => {
                let settings = store.settings().unwrap_or_default();
                let rows = settings.mcp_servers.iter();
                (SOURCE_APP, rows.map(|(name, def)| row(name, def)).collect())
            }
            None => (SOURCE_AGENT, self.cli.list(cancel, provider, dir).await?),
        };
        Ok(ServerList {
            source: source.to_owned(),
            servers,
        })
    }

    pub async fn missing(
        &self,
        cancel: &CancellationToken,
        provider: &dyn Provider,
        dir: &Path,
        names: &[String],
        wait: bool,
    ) -> Result<Presence, AgentError> {
        if names.is_empty() {
            return Ok(Presence::All);
        }
        let have: Vec<String> = match self.app() {
            Some(store) => store
                .settings()
                .unwrap_or_default()
                .mcp_servers
                .into_keys()
                .collect(),
            None => match self
                .cli
                .presence(cancel, provider, dir, names, wait)
                .await?
            {
                Some(servers) => servers.into_iter().map(|server| server.name).collect(),
                None => return Ok(Presence::Unknown),
            },
        };
        Ok(names
            .iter()
            .find(|name| !have.contains(name))
            .map_or(Presence::All, |name| Presence::Missing(name.clone())))
    }

    /// The refusal for a ticked server that is gone.
    pub fn gone(&self, provider: &dyn Provider, name: &str) -> SettingsError {
        let agent = match self.app() {
            Some(_) => AGENT_LABEL,
            None => provider.label(),
        };
        SettingsError::ServerGone {
            name: name.to_owned(),
            agent: agent.to_owned(),
        }
    }

    /// What a run passes for `names`: the app's MCP file when hermetic, else the names.
    pub async fn wire(
        &self,
        cancel: &CancellationToken,
        launch: &Launch,
        names: &[String],
    ) -> Result<Ticked, SettingsError> {
        if names.is_empty() {
            return Ok(Ticked::default());
        }
        let Some(store) = self.app() else {
            return Ok(Ticked {
                user_mcp: names.to_vec(),
                ..Ticked::default()
            });
        };
        let settings = store.settings().unwrap_or_default();
        let provider = launch.provider.as_ref();
        let mut picked = Settings::default();
        for name in names {
            let mut def = settings
                .mcp_servers
                .get(name)
                .cloned()
                .ok_or_else(|| self.gone(provider, name))?;
            def.enabled = None;
            picked.mcp_servers.insert(name.clone(), def);
        }
        let resolution = store.resolution(cancel, &picked).await;
        let input = picked
            .agent_settings(provider.id(), &|text| resolution.text(text))
            .map_err(SettingsError::launch)?;
        let data = provider
            .mcp_config(&input.mcp)
            .map_err(SettingsError::launch)?;
        let (app, files) = store.write_files(
            launch,
            NativeConfig {
                files: vec![NativeFile {
                    role: "mcp".to_owned(),
                    name: "mcp.json".to_owned(),
                    data,
                    inline: false,
                }],
                ..NativeConfig::default()
            },
        )?;
        Ok(Ticked {
            mcp_config: app.files.get("mcp").cloned(),
            user_mcp: Vec::new(),
            secrets: resolution.into_used(),
            _files: Some(files),
        })
    }
}
