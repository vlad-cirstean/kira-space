//! `CustomScriptsService`: the calls the run panel makes, over the loader of the run files.

use std::path::Path;
use std::sync::{Arc, OnceLock};

use kira_base::clock::Clock;
use kira_config::SchemaError;
use kira_service::{BoxFuture, Ctx, Registry, Service, ServiceError, codes};
use kira_svc_agents::provider::Catalog;
use kira_svc_secrets::Secrets;
use kira_svc_store::Db;
use kira_wire::bridge::{
    CUSTOM_SCRIPTS_SERVICE_CREATE, CUSTOM_SCRIPTS_SERVICE_DELETE,
    CUSTOM_SCRIPTS_SERVICE_DELETE_COLLECTION, CUSTOM_SCRIPTS_SERVICE_FILE,
    CUSTOM_SCRIPTS_SERVICE_FORM, CUSTOM_SCRIPTS_SERVICE_LIST, CUSTOM_SCRIPTS_SERVICE_MOVE,
    CUSTOM_SCRIPTS_SERVICE_RENAME_COLLECTION, CUSTOM_SCRIPTS_SERVICE_REORDER,
    CUSTOM_SCRIPTS_SERVICE_REORDER_COLLECTIONS, CUSTOM_SCRIPTS_SERVICE_SAVE_FILE,
    CUSTOM_SCRIPTS_SERVICE_SET_SCHEDULE_TARGET, CUSTOM_SCRIPTS_SERVICE_SET_SECRETS,
};
use kira_wire::channels::CUSTOM_SCRIPTS_CHANGED;

use crate::loader::{Loader, LoaderOptions};
use crate::model::ScriptsError;
use crate::store::ScriptStore;

pub struct Options<'a> {
    /// The app's home folder.
    pub home: &'a Path,
    pub db: Db,
    pub secrets: Arc<Secrets>,
    pub clock: Arc<dyn Clock>,
    /// The model aliases a smart run may name.
    pub models: Catalog,
}

pub struct CustomScriptsService {
    loader: Arc<Loader>,
    secrets: Arc<Secrets>,
    /// Where snapshots are told, known once the backend started.
    ctx: Arc<OnceLock<Ctx>>,
}

/// A caller mistake is told as one; anything else is internal.
fn failed(error: ScriptsError) -> ServiceError {
    match error {
        ScriptsError::Conflict => ServiceError::text(codes::CONFLICT, error),
        ScriptsError::Required(field) => ServiceError::required(field),
        ScriptsError::Contract(text) => ServiceError::contract(text),
        ScriptsError::Invalid(_)
        | ScriptsError::BadRequest(_)
        | ScriptsError::NotFound(_)
        | ScriptsError::SecretStoreOff(_) => ServiceError::text(codes::BAD_REQUEST, error),
        error => ServiceError::new(codes::INTERNAL, error.to_string()),
    }
}

/// For the file text calls, where a file that is not there is not found.
fn file_failed(error: ScriptsError) -> ServiceError {
    match error {
        ScriptsError::NotFound(_) => ServiceError::text(codes::NOT_FOUND, error),
        error => failed(error),
    }
}

impl CustomScriptsService {
    /// Reads and creates nothing before the service starts.
    pub fn new(options: Options<'_>) -> Result<Arc<Self>, SchemaError> {
        let clock = Arc::clone(&options.clock);
        let store = Arc::new(ScriptStore::new(
            options.db,
            Arc::clone(&options.secrets),
            options.clock,
            options.models.clone(),
        ));
        let ctx: Arc<OnceLock<Ctx>> = Arc::default();
        let events = Arc::clone(&ctx);
        let loader = Loader::new(LoaderOptions {
            dir: options.home.join("config").join("runs"),
            home: options.home.to_path_buf(),
            app: "Space".to_owned(),
            space_keys: true,
            models: options.models,
            projection: store.clone(),
            rows: store.clone(),
            secrets: store,
            now: Box::new(move || clock.now().timestamp().as_millisecond()),
            emit: Box::new(move |snapshot| {
                if let Some(ctx) = events.get() {
                    ctx.events().emit(CUSTOM_SCRIPTS_CHANGED, snapshot.clone());
                }
            }),
            on_change: Box::new(|| {}),
        })?;
        Ok(Arc::new(Self {
            loader,
            secrets: options.secrets,
            ctx,
        }))
    }

    pub fn loader(&self) -> &Arc<Loader> {
        &self.loader
    }

    async fn run<T: Send + 'static>(
        &self,
        ctx: &Ctx,
        work: impl FnOnce(&Loader) -> Result<T, ScriptsError> + Send + 'static,
    ) -> Result<T, ServiceError> {
        let loader = Arc::clone(&self.loader);
        ctx.blocking(move || work(&loader)).await?.map_err(failed)
    }

    /// Reads the storage key, which may wait for a person, before a call seals or names values.
    async fn key(&self, ctx: &Ctx) {
        if let Err(error) = self.secrets.status(ctx).await {
            tracing::warn!(scope = "config", error = %error.message, "runs: storage key");
        }
    }

    async fn follow(self: Arc<Self>, ctx: Ctx) -> Result<(), ServiceError> {
        self.ctx.set(ctx.clone()).ok();
        let (loader, blocking) = (Arc::clone(&self.loader), ctx.clone());
        let watch = ctx
            .blocking(move || {
                loader.start(move |loader| {
                    // The work runs whether or not its end is waited for.
                    drop(blocking.blocking(move || loader.reload()));
                })
            })
            .await?;
        if let Some((watch, run)) = watch {
            let stopping = ctx.clone();
            ctx.spawn("runs-watch", async move {
                let mut run = std::pin::pin!(run);
                tokio::select! {
                    () = &mut run => {}
                    () = stopping.cancelled() => {
                        watch.stop();
                        run.await;
                    }
                }
                Ok(())
            });
        }
        Ok(())
    }
}

impl Service for CustomScriptsService {
    fn name(&self) -> &'static str {
        "customscripts"
    }

    fn register(self: Arc<Self>, to: &mut Registry) {
        to.method(
            CUSTOM_SCRIPTS_SERVICE_LIST,
            |s: Arc<Self>, ctx, _| async move {
                s.key(&ctx).await;
                s.run(&ctx, |l| l.snapshot()).await
            },
        );
        to.method(
            CUSTOM_SCRIPTS_SERVICE_CREATE,
            |s: Arc<Self>, ctx, (args,)| async move {
                s.key(&ctx).await;
                s.run(&ctx, move |l| l.create(args.fields, &args.secret_values))
                    .await
            },
        );
        to.method(
            CUSTOM_SCRIPTS_SERVICE_DELETE,
            |s: Arc<Self>, ctx, (args,)| async move {
                s.run(&ctx, move |l| l.delete(&args.id)).await
            },
        );
        to.method(
            CUSTOM_SCRIPTS_SERVICE_FILE,
            |s: Arc<Self>, ctx, (args,)| async move {
                let loader = Arc::clone(&s.loader);
                ctx.blocking(move || loader.view(&args.file))
                    .await?
                    .map_err(file_failed)
            },
        );
        to.method(
            CUSTOM_SCRIPTS_SERVICE_SAVE_FILE,
            |s: Arc<Self>, ctx, (args,)| async move {
                let loader = Arc::clone(&s.loader);
                ctx.blocking(move || loader.save_file(&args.file, &args.text, &args.base_hash))
                    .await?
                    .map_err(file_failed)
            },
        );
        to.method(
            CUSTOM_SCRIPTS_SERVICE_FORM,
            |s: Arc<Self>, ctx, (args,)| async move { s.run(&ctx, move |l| l.form(&args)).await },
        );
        to.method(
            CUSTOM_SCRIPTS_SERVICE_MOVE,
            |s: Arc<Self>, ctx, (args,)| async move {
                s.run(&ctx, move |l| {
                    l.move_script(&args.id, &args.collection, args.before_id.as_deref())
                })
                .await
            },
        );
        to.method(
            CUSTOM_SCRIPTS_SERVICE_RENAME_COLLECTION,
            |s: Arc<Self>, ctx, (args,)| async move {
                s.run(&ctx, move |l| {
                    l.rename_collection(&args.name, &args.new_name)
                })
                .await
            },
        );
        to.method(
            CUSTOM_SCRIPTS_SERVICE_DELETE_COLLECTION,
            |s: Arc<Self>, ctx, (args,)| async move {
                s.run(&ctx, move |l| l.delete_collection(&args.name)).await
            },
        );
        to.method(
            CUSTOM_SCRIPTS_SERVICE_SET_SECRETS,
            |s: Arc<Self>, ctx, (args,)| async move {
                s.key(&ctx).await;
                s.run(&ctx, move |l| l.set_secrets(&args.id, &args.values))
                    .await
            },
        );
        to.method(
            CUSTOM_SCRIPTS_SERVICE_SET_SCHEDULE_TARGET,
            |s: Arc<Self>, ctx, (args,)| async move {
                s.run(&ctx, move |l| {
                    l.set_schedule_target(&args.id, &args.task_id, &args.branch_id)
                })
                .await
            },
        );
        to.method(
            CUSTOM_SCRIPTS_SERVICE_REORDER,
            |s: Arc<Self>, ctx, (args,)| async move {
                s.run(&ctx, move |l| l.reorder(&args.collection, &args.ids))
                    .await
            },
        );
        to.method(
            CUSTOM_SCRIPTS_SERVICE_REORDER_COLLECTIONS,
            |s: Arc<Self>, ctx, (args,)| async move {
                s.run(&ctx, move |l| l.reorder_collections(&args.names))
                    .await
            },
        );
    }

    fn start(self: Arc<Self>, ctx: Ctx) -> BoxFuture<'static, Result<(), ServiceError>> {
        Box::pin(self.follow(ctx))
    }
}
