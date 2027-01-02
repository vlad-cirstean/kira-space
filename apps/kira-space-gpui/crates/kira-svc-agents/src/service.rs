//! The providers as the backend serves them: their display facts, the installer doors and the
//! shared listings.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use futures_util::future::BoxFuture;
use kira_base::clock::Clock;
use kira_base::sync::lock;
use kira_service::{Ctx, Flight, Registry as Methods, Service, ServiceError, codes};
use kira_wire::agentsvc::{Entry, Info, ModelOption};
use kira_wire::bridge::{AGENT_SERVICE_INFO, AGENT_SERVICE_INFO_FOR, AGENT_SERVICE_LIST};
use kira_wire::door::{InstallCommand, InstallResult, InstallServer};
use kira_wire::door_out::{DOOR_INSTALLER_COMMAND, DOOR_INSTALLER_INSTALL, DOOR_INSTALLER_STATUS};
use kira_wire::harness::UserServer;
use kira_wire::{Empty, door};
use tokio_util::sync::CancellationToken;

use crate::claude::Claude;
use crate::error::AgentError;
use crate::lookup::{Environ, Lookup, ShellLookup};
use crate::opencode::{Links, LoginProfile, Opencode, Seams};
use crate::provider::{Locator, Provider};
use crate::registry::{Registry, Selector};
use crate::user_servers::UserServers;

/// Runs an install in place of the provider's CLI, for a test program.
pub trait InstallOverride: Send + Sync {
    fn install(&self, ctx: Ctx, server: InstallServer) -> BoxFuture<'static, InstallResult>;
}

pub struct Config {
    pub environ: Environ,
    pub shell: Arc<dyn ShellLookup>,
    /// The places probed outside the user's home.
    pub claude_system_paths: Vec<PathBuf>,
    pub opencode_system_paths: Vec<PathBuf>,
    pub clock: Arc<dyn Clock>,
    /// How long a server list is reused, and how long it answers a presence check.
    pub list_ttl: Duration,
    pub presence_ttl: Duration,
    /// Reads `agent.provider`.
    pub current: Arc<dyn Fn() -> String + Send + Sync>,
    pub installer: Option<Arc<dyn InstallOverride>>,
}

/// One provider and one folder or program.
type Key = (&'static str, String);

#[derive(Default)]
struct Shared {
    servers: Flight<Key, Vec<UserServer>>,
    models: Flight<Key, Vec<String>>,
}

pub struct AgentsService {
    registry: Arc<Registry>,
    selector: Selector,
    environ: Environ,
    installer: Option<Arc<dyn InstallOverride>>,
    clock: Arc<dyn Clock>,
    list_ttl: Duration,
    presence_ttl: Duration,
    lists: Mutex<HashMap<&'static str, Arc<UserServers>>>,
    shared: Shared,
    /// The backend's context, which the shared work runs under.
    ctx: OnceLock<Ctx>,
}

struct HostLinks;

impl Links for HostLinks {
    fn link(&self, target: &Path, link: &Path) -> Result<(), String> {
        kira_files::Service::host_private()
            .symlink(target, link)
            .map_err(|error| error.to_string())
    }
}

/// The error a caller gets for a provider's failure.
pub fn refused(error: AgentError) -> ServiceError {
    ServiceError::new(codes::INTERNAL, error.message)
}

fn describe(provider: &dyn Provider) -> Info {
    let catalog = provider.models();
    Info {
        id: provider.id().to_owned(),
        label: provider.label().to_owned(),
        product_label: provider.product_label().to_owned(),
        command: provider.command().to_owned(),
        headless_label: provider.headless_label().to_owned(),
        models: catalog
            .aliases
            .into_iter()
            .map(|id| ModelOption {
                label: provider.model_label(&id),
                id,
            })
            .collect(),
        default_model: catalog.default,
        hooks: provider.hook_host().is_some(),
        usage: provider.usage_windows(),
    }
}

/// A shared call's answer, or this caller leaving it.
async fn waited<T>(
    cancel: &CancellationToken,
    listing: impl Future<Output = Result<T, ServiceError>>,
) -> Result<T, AgentError> {
    tokio::select! {
        answer = listing => answer.map_err(|error| AgentError::failed(error.message)),
        () = cancel.cancelled() => Err(AgentError::failed("cancelled")),
    }
}

impl AgentsService {
    pub fn new(config: Config) -> Self {
        let lookup = Arc::new(Lookup::new(Arc::clone(&config.environ), config.shell));
        let claude = Claude::new(Arc::clone(&lookup), config.claude_system_paths);
        let opencode_lists = Arc::new(UserServers::new(
            Arc::clone(&config.clock),
            config.list_ttl,
            config.presence_ttl,
        ));
        let opencode = Opencode::new(Seams {
            lookup,
            system_paths: config.opencode_system_paths,
            clock: Arc::clone(&config.clock),
            links: Arc::new(HostLinks),
            profile: Arc::new(LoginProfile),
            user_servers: Arc::clone(&opencode_lists),
        });
        let lists = HashMap::from([(opencode.id(), opencode_lists)]);
        let registry = Arc::new(Registry::new(vec![Arc::new(claude), Arc::new(opencode)]));
        Self {
            selector: Selector::new(Arc::clone(&registry), config.current),
            registry,
            environ: config.environ,
            installer: config.installer,
            clock: config.clock,
            list_ttl: config.list_ttl,
            presence_ttl: config.presence_ttl,
            lists: Mutex::new(lists),
            shared: Shared::default(),
            ctx: OnceLock::new(),
        }
    }

    pub fn registry(&self) -> Arc<Registry> {
        Arc::clone(&self.registry)
    }

    pub fn selector(&self) -> Selector {
        self.selector.clone()
    }

    fn started(&self) -> Result<&Ctx, AgentError> {
        self.ctx
            .get()
            .ok_or_else(|| AgentError::failed("the agent providers have not started"))
    }

    fn lists(&self, provider: &'static str) -> Arc<UserServers> {
        Arc::clone(lock(&self.lists).entry(provider).or_insert_with(|| {
            Arc::new(UserServers::new(
                Arc::clone(&self.clock),
                self.list_ttl,
                self.presence_ttl,
            ))
        }))
    }

    /// The user's own servers for `dir`: a trusted list, else one listing shared by every caller.
    /// A caller that leaves does not end it.
    pub async fn user_servers(
        &self,
        cancel: &CancellationToken,
        provider: Arc<dyn Provider>,
        dir: &Path,
    ) -> Result<Vec<UserServer>, AgentError> {
        let lists = self.lists(provider.id());
        if let Some(servers) = lists.fresh(dir) {
            return Ok(servers);
        }
        let ctx = self.started()?;
        let key = (provider.id(), dir.to_string_lossy().into_owned());
        let listing = self.shared.servers.run(ctx, "agent server list", key, {
            let (dir, environ) = (dir.to_path_buf(), Arc::clone(&self.environ));
            move |ctx: Ctx| async move {
                let (_ctx, token) = ctx.cancellable();
                let locator: &dyn Locator = provider.as_ref();
                let command = provider.list_command();
                let listed = lists.list(&token, locator, command, environ(), &dir).await;
                listed.map_err(refused)
            }
        });
        waited(cancel, listing).await
    }

    /// A list that answers whether `want` exist, reused longer than
    /// [`AgentsService::user_servers`]. `None`: not ready; `wait` false never blocks.
    pub async fn presence(
        self: &Arc<Self>,
        cancel: &CancellationToken,
        provider: Arc<dyn Provider>,
        dir: &Path,
        want: &[String],
        wait: bool,
    ) -> Result<Option<Vec<UserServer>>, AgentError> {
        let lists = self.lists(provider.id());
        if let Some(servers) = lists.present(dir, want) {
            return Ok(Some(servers));
        }
        if wait || self.presence_ttl.is_zero() {
            return self.user_servers(cancel, provider, dir).await.map(Some);
        }
        let (this, at) = (Arc::clone(self), dir.to_path_buf());
        self.started()?.spawn("agent server presence", async move {
            let never = CancellationToken::new();
            // A failed listing was logged by its flight.
            this.user_servers(&never, provider, &at).await.ok();
            Ok(())
        });
        Ok(lists.complete(dir, want))
    }

    /// The models `provider` lists for the program `bin`; empty for one that lists none.
    pub async fn list_models(
        &self,
        cancel: &CancellationToken,
        provider: Arc<dyn Provider>,
        bin: &str,
    ) -> Result<Vec<String>, AgentError> {
        if provider.model_lister().is_none() {
            return Ok(Vec::new());
        }
        let key = (provider.id(), bin.to_owned());
        let bin = bin.to_owned();
        let listing = self.shared.models.run(
            self.started()?,
            "agent model list",
            key,
            move |ctx: Ctx| async move {
                let (_ctx, token) = ctx.cancellable();
                match provider.model_lister() {
                    Some(lister) => lister.list_models(&token, &bin).await.map_err(refused),
                    None => Ok(Vec::new()),
                }
            },
        );
        waited(cancel, listing).await
    }

    async fn list(&self, ctx: &Ctx) -> Result<Vec<Entry>, ServiceError> {
        let registry = self.registry();
        ctx.blocking(move || {
            registry
                .ids()
                .into_iter()
                .filter_map(|id| registry.get(id))
                .map(|provider| {
                    let info = describe(provider.as_ref());
                    Entry {
                        id: info.id,
                        label: info.label,
                        product_label: info.product_label,
                        command: info.command,
                        headless_label: info.headless_label,
                        models: info.models,
                        default_model: info.default_model,
                        hooks: info.hooks,
                        usage: info.usage,
                        available: provider.available().is_ok(),
                    }
                })
                .collect()
        })
        .await
    }

    async fn install_status(&self, ctx: &Ctx) -> Result<door::InstallStatus, ServiceError> {
        if self.installer.is_some() {
            return Ok(door::InstallStatus::default());
        }
        let provider = self.selector.active();
        ctx.blocking(move || provider.installer().status()).await
    }

    fn install_command(&self, server: &InstallServer) -> InstallCommand {
        let command = self.selector.active().installer().command(
            &server.name,
            &server.url,
            Path::new(&server.helper_path),
        );
        InstallCommand { command }
    }

    async fn install(&self, ctx: &Ctx, server: InstallServer) -> InstallResult {
        if let Some(installer) = &self.installer {
            return installer.install(ctx.clone(), server).await;
        }
        let provider = self.selector.active();
        let (_ctx, token) = ctx.cancellable();
        let helper = PathBuf::from(&server.helper_path);
        provider
            .installer()
            .install(&token, &server.name, &server.url, &helper)
            .await
    }
}

impl Service for AgentsService {
    fn name(&self) -> &'static str {
        "agents"
    }

    fn register(self: Arc<Self>, to: &mut Methods) {
        to.method(AGENT_SERVICE_INFO, |service: Arc<Self>, _, _| async move {
            Ok(describe(service.selector.active().as_ref()))
        });
        to.method(
            AGENT_SERVICE_INFO_FOR,
            |service: Arc<Self>, _, (id,): (String,)| async move {
                let provider = service.selector.of(&id).map_err(refused)?;
                Ok(describe(provider.as_ref()))
            },
        );
        to.method(
            AGENT_SERVICE_LIST,
            |service: Arc<Self>, ctx, _| async move { service.list(&ctx).await },
        );
        to.door(
            DOOR_INSTALLER_STATUS,
            |service: Arc<Self>, ctx, _: Empty| async move { service.install_status(&ctx).await },
        );
        to.door(
            DOOR_INSTALLER_COMMAND,
            |service: Arc<Self>, _, server: InstallServer| async move {
                Ok(service.install_command(&server))
            },
        );
        to.door(
            DOOR_INSTALLER_INSTALL,
            |service: Arc<Self>, ctx, server: InstallServer| async move {
                Ok(service.install(&ctx, server).await)
            },
        );
    }

    fn start(self: Arc<Self>, ctx: Ctx) -> BoxFuture<'static, Result<(), ServiceError>> {
        self.ctx.set(ctx).ok();
        Box::pin(async { Ok(()) })
    }
}

#[cfg(test)]
mod tests;
