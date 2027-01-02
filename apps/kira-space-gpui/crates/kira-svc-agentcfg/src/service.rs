//! `AgentSettingsService` and `AgentContextService`, and the watches of the agent settings folder.

use std::future::Future;
use std::path::PathBuf;
use std::sync::Arc;

use futures_util::future::BoxFuture;
use kira_base::clock::Clock;
use kira_config::FolderWatch;
use kira_files::watch::ServiceWatchError;
use kira_messages::messages::catalog::backend::CORE_AGENT_SETTINGS_UNAVAILABLE_BODY;
use kira_service::{Ctx, Registry, Service, ServiceError, codes};
use kira_svc_agents::registry::Registry as Providers;
use kira_svc_secrets::Secrets;
use kira_svc_store::{Db, LastValid};
use kira_wire::agentcfg::View;
use kira_wire::agentctx::View as ContextView;
use kira_wire::bridge::{
    AGENT_CONTEXT_SERVICE_GET, AGENT_CONTEXT_SERVICE_SAVE, AGENT_SETTINGS_SERVICE_DELETE_SECRET,
    AGENT_SETTINGS_SERVICE_GET, AGENT_SETTINGS_SERVICE_SAVE, AGENT_SETTINGS_SERVICE_SET_SECRET,
};
use kira_wire::channels::{AGENT_CONTEXT_CHANGED, AGENT_SETTINGS_CHANGED};
use kira_wire::{Channel, Secret};
use tokio::sync::Notify;

use crate::app_secrets::AppSecrets;
use crate::context::{ContextError, ContextStore, Options as ContextOptions};
use crate::error::SettingsError;
use crate::store::{Hermetic, LoginShellEnv, Options, Store};

const APP: &str = "Space";
/// The key of the folder's last good settings.
const FOLDER: &str = "agent";

pub struct Config {
    /// The app's home.
    pub home: PathBuf,
    pub db: Db,
    pub secrets: Arc<Secrets>,
    pub providers: Arc<Providers>,
    pub hermetic: Hermetic,
    pub clock: Arc<dyn Clock>,
}

pub struct AgentSettingsService {
    /// `None`: the folder's schema could not be built; launches take no settings.
    store: Option<Arc<Store>>,
    secrets: Arc<AppSecrets>,
    /// The run files a crash left are under these.
    sweep: [PathBuf; 2],
}

impl AgentSettingsService {
    pub fn new(config: Config) -> Self {
        let Config {
            home,
            db,
            secrets,
            providers,
            hermetic,
            clock,
        } = config;
        let secrets = Arc::new(AppSecrets::new(db.clone(), secrets, Arc::clone(&clock)));
        let store = Store::new(Options {
            dir: home.join("config").join(FOLDER),
            projection: Box::new(LastValid::new(db, FOLDER)),
            providers,
            secrets: Some(secrets.clone()),
            shell: Box::new(LoginShellEnv),
            environ: kira_process::run::own_env(),
            app: APP.to_owned(),
            hermetic: Some(hermetic),
            clock,
        });
        let store = store
            .inspect_err(
                |error| tracing::warn!(scope = "agentcfg", err = %error, "agent settings: off"),
            )
            .ok()
            .map(Arc::new);
        Self {
            store,
            secrets,
            sweep: [home.join("ade").join("runs"), home.join("automations-mcp")],
        }
    }

    /// What launches read the settings from.
    pub fn store(&self) -> Option<Arc<Store>> {
        self.store.clone()
    }

    fn open_store(&self) -> Result<Arc<Store>, ServiceError> {
        self.store().ok_or_else(|| {
            ServiceError::text(codes::INTERNAL, CORE_AGENT_SETTINGS_UNAVAILABLE_BODY.text())
        })
    }

    /// Runs `work` on the store where it may block, with the storage key read.
    async fn with_store(
        &self,
        ctx: &Ctx,
        work: impl FnOnce(&Store) -> Result<(), SettingsError> + Send + 'static,
    ) -> Result<View, ServiceError> {
        let store = self.open_store()?;
        self.secrets.ready(ctx).await?;
        ctx.blocking(move || {
            work(&store).map_err(refused)?;
            store.view().map_err(refused)
        })
        .await?
    }

    async fn set_secret(
        &self,
        ctx: &Ctx,
        name: String,
        value: Secret,
    ) -> Result<View, ServiceError> {
        let status = self.secrets.ready(ctx).await?;
        self.with_store(ctx, move |store| match store.set_secret(&name, &value) {
            Err(SettingsError::Failed(why)) if !status.available => {
                Err(SettingsError::Failed(status.reason.unwrap_or(why)))
            }
            done => done,
        })
        .await
    }

    async fn watch(store: Arc<Store>, ctx: Ctx) -> Result<(), ServiceError> {
        // The first read records the last good settings.
        let first = Arc::clone(&store);
        ctx.blocking(move || first.settings()).await?;
        let changed = Arc::new(Notify::new());
        let signal = Arc::clone(&changed);
        let watch = store.watch(move || signal.notify_one());
        let read = move || {
            store.settings();
        };
        follow(ctx, watch, changed, AGENT_SETTINGS_CHANGED, read).await
    }
}

/// Reads the folder again and tells the windows after each debounced change, until the context
/// ends. A folder that cannot be watched is logged only.
async fn follow(
    ctx: Ctx,
    watch: Result<(FolderWatch, impl Future<Output = ()>), ServiceWatchError>,
    changed: Arc<Notify>,
    channel: Channel<()>,
    read: impl Fn() + Clone + Send + 'static,
) -> Result<(), ServiceError> {
    let (watch, driven) = match watch {
        Ok(watch) => watch,
        Err(error) => {
            tracing::warn!(scope = "agentcfg", err = %error, "{}: watch folder", channel.name());
            return Ok(());
        }
    };
    let serve = async {
        loop {
            changed.notified().await;
            ctx.blocking(read.clone()).await?;
            ctx.events().emit(channel, ());
        }
    };
    let served: Result<(), ServiceError> = tokio::select! {
        () = driven => Ok(()),
        served = serve => served,
        () = ctx.cancelled() => Ok(()),
    };
    drop(watch);
    served
}

pub struct ContextConfig {
    /// The app's home.
    pub home: PathBuf,
    pub db: Db,
    pub providers: Arc<Providers>,
    pub clock: Arc<dyn Clock>,
    /// The settings whose section joins the context's in the folder's `AGENTS.md`.
    pub settings: Option<Arc<Store>>,
}

pub struct AgentContextService {
    /// `None`: the store could not be built; launches take no context.
    store: Option<Arc<ContextStore>>,
    settings: Option<Arc<Store>>,
}

impl AgentContextService {
    pub fn new(config: ContextConfig) -> Self {
        let ContextConfig {
            home,
            db,
            providers,
            clock,
            settings,
        } = config;
        let keeps_on_resume = Arc::new(move || {
            let ids = providers.ids().into_iter();
            ids.filter_map(|id| providers.get(id))
                .filter(|provider| provider.keeps_context_on_resume())
                .map(|provider| provider.product_label().to_owned())
                .collect()
        });
        let store = ContextStore::new(ContextOptions {
            dir: home.join("config").join(FOLDER),
            snapshot_dir: home.join("agent-context"),
            projection: Box::new(LastValid::new(db, FOLDER)),
            app: APP.to_owned(),
            keeps_on_resume,
            clock,
        });
        let store = store
            .inspect_err(
                |error| tracing::warn!(scope = "agentcfg", err = %error, "agent context: off"),
            )
            .ok()
            .map(Arc::new);
        Self { store, settings }
    }

    /// What launches take the context from.
    pub fn store(&self) -> Option<Arc<ContextStore>> {
        self.store.clone()
    }

    /// Runs `work` on the store where it may block.
    async fn with_store(
        &self,
        ctx: &Ctx,
        work: impl FnOnce(&ContextStore) -> Result<ContextView, ContextError> + Send + 'static,
    ) -> Result<ContextView, ServiceError> {
        let store = self.store().ok_or_else(|| {
            ServiceError::new(codes::INTERNAL, "agent context: unavailable".to_owned())
        })?;
        ctx.blocking(move || work(&store).map_err(context_refused))
            .await?
    }

    async fn watch(
        store: Arc<ContextStore>,
        settings: Option<Arc<Store>>,
        ctx: Ctx,
    ) -> Result<(), ServiceError> {
        // The first read records the last good text. The docs are written before the watch, which
        // would take them for a change.
        let first = Arc::clone(&store);
        ctx.blocking(move || {
            first.view();
            if let Some(settings) = settings
                && let Err(error) = settings.write_docs(first.doc_model())
            {
                tracing::warn!(scope = "agentcfg", err = %error, "agent settings: write docs");
            }
        })
        .await?;
        let changed = Arc::new(Notify::new());
        let signal = Arc::clone(&changed);
        let watch = store.watch(move || signal.notify_one());
        let read = move || {
            store.view();
        };
        follow(ctx, watch, changed, AGENT_CONTEXT_CHANGED, read).await
    }
}

fn context_refused(error: ContextError) -> ServiceError {
    let code = match error {
        ContextError::Conflict => codes::CONFLICT,
        ContextError::Invalid(_) => codes::BAD_REQUEST,
        ContextError::Failed(_) => codes::INTERNAL,
    };
    ServiceError::new(code, error.to_string())
}

impl Service for AgentContextService {
    fn name(&self) -> &'static str {
        "agent context"
    }

    fn register(self: Arc<Self>, to: &mut Registry) {
        to.method(
            AGENT_CONTEXT_SERVICE_GET,
            |service: Arc<Self>, ctx, _| async move {
                service.with_store(&ctx, |store| Ok(store.view())).await
            },
        );
        to.method(
            AGENT_CONTEXT_SERVICE_SAVE,
            |service: Arc<Self>, ctx, (args,)| async move {
                service
                    .with_store(&ctx, move |store| store.save(&args.text, &args.base_hash))
                    .await
            },
        );
    }

    fn start(self: Arc<Self>, ctx: Ctx) -> BoxFuture<'static, Result<(), ServiceError>> {
        Box::pin(async move {
            if let Some(store) = self.store() {
                let own = ctx.clone();
                ctx.spawn(
                    "agent context watch",
                    Self::watch(store, self.settings.clone(), own),
                );
            }
            Ok(())
        })
    }
}

/// The error a caller gets for a refused settings call.
fn refused(error: SettingsError) -> ServiceError {
    let code = match error {
        SettingsError::Conflict => codes::CONFLICT,
        SettingsError::Invalid(_) | SettingsError::SecretName | SettingsError::SecretValue => {
            codes::BAD_REQUEST
        }
        SettingsError::NoStore => codes::SECRET_STORE,
        SettingsError::ServerGone { .. } | SettingsError::Launch(_) | SettingsError::Failed(_) => {
            codes::INTERNAL
        }
    };
    ServiceError::new(code, error.to_string())
}

impl Service for AgentSettingsService {
    fn name(&self) -> &'static str {
        "agent settings"
    }

    fn register(self: Arc<Self>, to: &mut Registry) {
        to.method(
            AGENT_SETTINGS_SERVICE_GET,
            |service: Arc<Self>, ctx, _| async move { service.with_store(&ctx, |_| Ok(())).await },
        );
        to.method(
            AGENT_SETTINGS_SERVICE_SAVE,
            |service: Arc<Self>, ctx, (args,)| async move {
                service
                    .with_store(&ctx, move |store| store.save(&args.text, &args.base_hash))
                    .await
            },
        );
        to.method(
            AGENT_SETTINGS_SERVICE_SET_SECRET,
            |service: Arc<Self>, ctx, (args,)| async move {
                service
                    .set_secret(&ctx, args.name, Secret(args.value))
                    .await
            },
        );
        to.method(
            AGENT_SETTINGS_SERVICE_DELETE_SECRET,
            |service: Arc<Self>, ctx, (args,)| async move {
                service
                    .with_store(&ctx, move |store| store.delete_secret(&args.name))
                    .await
            },
        );
    }

    fn start(self: Arc<Self>, ctx: Ctx) -> BoxFuture<'static, Result<(), ServiceError>> {
        self.secrets.attach(ctx.clone());
        Box::pin(async move {
            let Some(store) = self.store() else {
                return Ok(());
            };
            let (swept, dirs) = (Arc::clone(&store), self.sweep.clone());
            let result = ctx
                .blocking(move || swept.sweep(&[&dirs[0], &dirs[1]]))
                .await?;
            if let Err(error) = result {
                tracing::warn!(scope = "agentcfg", err = %error, "agent settings: sweep old files");
            }
            let own = ctx.clone();
            ctx.spawn("agent settings watch", Self::watch(store, own));
            Ok(())
        })
    }

    fn stop(self: Arc<Self>) -> BoxFuture<'static, ()> {
        Box::pin(async move {
            if let Some(store) = &self.store {
                store.close();
            }
        })
    }
}
