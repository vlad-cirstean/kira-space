//! `AgentSettingsService`, and the watch of the agent settings folder.

use std::path::PathBuf;
use std::sync::Arc;

use futures_util::future::BoxFuture;
use kira_base::clock::Clock;
use kira_messages::messages::catalog::backend::CORE_AGENT_SETTINGS_UNAVAILABLE_BODY;
use kira_service::{Ctx, Registry, Service, ServiceError, codes};
use kira_svc_agents::registry::Registry as Providers;
use kira_svc_secrets::Secrets;
use kira_svc_store::{Db, LastValid};
use kira_wire::Secret;
use kira_wire::agentcfg::View;
use kira_wire::bridge::{
    AGENT_SETTINGS_SERVICE_DELETE_SECRET, AGENT_SETTINGS_SERVICE_GET, AGENT_SETTINGS_SERVICE_SAVE,
    AGENT_SETTINGS_SERVICE_SET_SECRET,
};
use kira_wire::channels::AGENT_SETTINGS_CHANGED;
use tokio::sync::Notify;

use crate::app_secrets::AppSecrets;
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
        let (watch, driven) = match store.watch(move || signal.notify_one()) {
            Ok(watch) => watch,
            Err(error) => {
                tracing::warn!(scope = "agentcfg", err = %error, "agent settings: watch folder");
                return Ok(());
            }
        };
        let serve = async {
            loop {
                changed.notified().await;
                let store = Arc::clone(&store);
                ctx.blocking(move || store.settings()).await?;
                ctx.events().emit(AGENT_SETTINGS_CHANGED, ());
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
