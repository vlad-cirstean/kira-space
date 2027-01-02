//! The service: what the app and the data program ask, over one engine.

use std::future::Future;
use std::sync::{Arc, OnceLock, Weak};
use std::time::Duration;

use kira_base::json;
use kira_service::{BoxFuture, Ctx, Registry, Service, ServiceError};
use kira_svc_store::Db;
use kira_wire::Empty;
use kira_wire::bridge::*;
use kira_wire::channels::{DOCKER_CHANGED, DOCKER_STATUS};
use kira_wire::docker::{
    ChangedEvent, ContainerDetail, InspectArgs, InspectResult, RecreateArgs, RecreateResult,
    Status, UpdateArgs, UpdateResult,
};
use kira_wire::door::DockerContexts;
use kira_wire::door_out::DOOR_DOCKER_CONTEXTS;

use crate::actions::{self, Claims};
use crate::detach::to_its_end;
use crate::disk::Sizes;
use crate::edit;
use crate::engine::{Client, Engine, EngineError, Env, escape};
use crate::events::KINDS;
use crate::exec::Execs;
use crate::logs::Logs;
use crate::raw;
use crate::resources;
use crate::restore::{BootProbe, Timing, Tracker, bridge_probe};
use crate::stats::Hub;
use crate::watcher::Watcher;

/// Of one list or detail.
const CALL_TIMEOUT: Duration = Duration::from_secs(15);

/// What a test program replaces.
pub struct Options {
    pub timing: Timing,
    pub boot_probe: BootProbe,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            timing: Timing::default(),
            boot_probe: bridge_probe(),
        }
    }
}

/// What exists once the service has started.
struct Parts {
    ctx: Ctx,
    engine: Arc<Engine>,
    sizes: Sizes,
    watcher: Arc<Watcher>,
    logs: Logs,
    stats: Hub,
    execs: Execs,
    restore: Arc<Tracker>,
    restarts: Claims,
    /// One update or recreate of a container at a time.
    edits: Arc<Claims>,
}

impl Parts {
    fn new(ctx: Ctx, db: Db, options: &Options) -> Self {
        let engine = Arc::new(Engine::new(ctx.clone(), Env::host()));
        // Restore asks the watcher and the watcher kicks restore.
        let watching: Arc<OnceLock<Weak<Watcher>>> = Arc::default();
        let told = watching.clone();
        let restore = Tracker::new(
            &ctx,
            engine.clone(),
            db,
            options.timing,
            options.boot_probe.clone(),
            Box::new(move || {
                let watcher = told.get().and_then(Weak::upgrade);
                watcher.is_some_and(|watcher| watcher.watching())
            }),
        );
        let kicked = restore.clone();
        let watcher = Watcher::new(ctx.clone(), engine.clone(), Box::new(move || kicked.kick()));
        watching.get_or_init(|| Arc::downgrade(&watcher));
        Self {
            sizes: Sizes::new(ctx.clone(), engine.clone()),
            logs: Logs::new(ctx.clone(), engine.clone()),
            stats: Hub::new(ctx.clone(), engine.clone()),
            execs: Execs::new(ctx.clone(), engine.clone()),
            restarts: Claims::default(),
            edits: Arc::default(),
            watcher,
            restore,
            engine,
            ctx,
        }
    }

    /// `work` over the client, within `limit`, failing as the wire says.
    async fn call<T, F: Future<Output = Result<T, EngineError>>>(
        &self,
        limit: Duration,
        work: impl FnOnce(Arc<Client>) -> F,
    ) -> Result<T, ServiceError> {
        let client = self.engine.for_call().await?;
        tokio::time::timeout(limit, work(client.clone()))
            .await
            .unwrap_or(Err(EngineError::Timeout))
            .map_err(|error| self.engine.failed(&client, error))
    }

    /// The limit of an action is [`actions::ACTION_TIMEOUT`], inside the action itself.
    async fn act<F: Future<Output = Result<(), EngineError>>>(
        &self,
        work: impl FnOnce(Arc<Client>) -> F,
    ) -> Result<(), ServiceError> {
        let client = self.engine.for_call().await?;
        work(client.clone())
            .await
            .map_err(|error| self.engine.failed(&client, error))
    }

    fn end_streams(&self) {
        self.stats.reset();
        self.logs.end_all();
        self.execs.end_all();
    }

    async fn use_context(&self, name: &str) -> Result<Status, ServiceError> {
        if !name.is_empty() {
            self.engine.check(name).await?;
        }
        self.engine.select(name);
        self.end_streams();
        self.watcher.restart();
        self.restore.context_changed();
        let status = self.engine.status(false).await;
        let events = self.ctx.events();
        events.emit(DOCKER_STATUS, status.clone());
        let kinds = KINDS.map(str::to_owned).into();
        events.emit(DOCKER_CHANGED, ChangedEvent { kinds });
        Ok(status)
    }

    async fn inspect_container(&self, id: &str) -> Result<ContainerDetail, ServiceError> {
        self.call(CALL_TIMEOUT, |client| async move {
            let path = format!("/containers/{}/json", escape(id, false)?);
            let bytes = client.get(&path).await?;
            let value = serde_json::from_slice(&bytes).map_err(EngineError::transport)?;
            let inspect: raw::Inspect = raw::whole(value)?;
            Ok(resources::detail_from_inspect(&inspect, shown(&bytes)))
        })
        .await
    }

    async fn inspect(&self, args: InspectArgs) -> Result<InspectResult, ServiceError> {
        self.call(CALL_TIMEOUT, |client| async move {
            let path = match args.kind.as_str() {
                "image" => format!("/images/{}/json", escape(&args.id, true)?),
                "volume" => format!("/volumes/{}", escape(&args.id, false)?),
                "network" => format!("/networks/{}", escape(&args.id, false)?),
                _ => {
                    let text = "kind must be image, volume or network";
                    return Err(ServiceError::contract(text).into());
                }
            };
            let raw = shown(&client.get(&path).await?);
            Ok(InspectResult { raw })
        })
        .await
    }

    /// Runs where a caller that leaves does not stop it between two steps.
    async fn update(&self, args: UpdateArgs) -> Result<UpdateResult, ServiceError> {
        let (engine, edits) = (self.engine.clone(), self.edits.clone());
        let work = async move {
            let client = engine.for_call().await?;
            edit::update(&client, engine.env(), &edits, args)
                .await
                .map_err(|error| engine.failed(&client, error))
        };
        to_its_end(&self.ctx, "docker update container", work).await
    }

    async fn recreate(&self, args: RecreateArgs) -> Result<RecreateResult, ServiceError> {
        let (engine, edits) = (self.engine.clone(), self.edits.clone());
        let work = async move {
            let client = engine.for_call().await?;
            edit::recreate(&client, engine.env(), &edits, args)
                .await
                .map_err(|error| engine.failed(&client, error))
        };
        to_its_end(&self.ctx, "docker recreate container", work).await
    }
}

/// The engine's answer indented by two spaces, its values and last newline as sent.
fn shown(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    match json::indent(&text) {
        Some(indented) => indented + &text[text.trim_end().len()..],
        None => text.into_owned(),
    }
}

fn window_key(key: &str) -> Result<(), ServiceError> {
    if key.is_empty() {
        return Err(ServiceError::required("windowKey"));
    }
    Ok(())
}

pub struct DockerService {
    db: Db,
    options: Options,
    parts: OnceLock<Parts>,
}

impl DockerService {
    pub fn new(db: Db, options: Options) -> Arc<Self> {
        Arc::new(Self {
            db,
            options,
            parts: OnceLock::new(),
        })
    }

    /// Calls come after the start.
    fn parts(&self) -> Result<&Parts, ServiceError> {
        self.parts
            .get()
            .ok_or_else(|| ServiceError::new(kira_service::codes::UNAVAILABLE, "docker: not ready"))
    }

    /// Ends what `window` watched and streamed. Nothing to end before the start.
    pub fn window_closed(&self, window: &str) {
        let Some(parts) = self.parts.get() else {
            return;
        };
        parts.watcher.unwatch(window);
        parts.stats.unsubscribe(window);
        parts.logs.close_window(window);
        parts.execs.close_window(window);
    }

    async fn contexts_by_name(
        self: Arc<Self>,
        _: Ctx,
        _: Empty,
    ) -> Result<DockerContexts, ServiceError> {
        let list = self.parts()?.engine.contexts().await?;
        let hosts = list.into_iter().map(|c| (c.name, c.host)).collect();
        Ok(DockerContexts { hosts })
    }

    fn register_engine(to: &mut Registry) {
        to.method(
            DOCKER_SERVICE_STATUS,
            |this: Arc<Self>, _, (args,)| async move {
                Ok(this.parts()?.engine.status(args.refresh).await)
            },
        );
        to.method(
            DOCKER_SERVICE_CONTEXTS,
            |this: Arc<Self>, _, _| async move { this.parts()?.engine.contexts().await },
        );
        to.method(
            DOCKER_SERVICE_USE_CONTEXT,
            |this: Arc<Self>, _, (args,)| async move { this.parts()?.use_context(&args.name).await },
        );
        to.method(
            DOCKER_SERVICE_DISK_USAGE,
            |this: Arc<Self>, _, _| async move { this.parts()?.sizes.disk_usage().await },
        );
        to.method(
            DOCKER_SERVICE_WATCH,
            |this: Arc<Self>, _, (args,)| async move {
                window_key(&args.window_key)?;
                this.parts()?.watcher.watch(&args.window_key);
                Ok(())
            },
        );
        to.method(
            DOCKER_SERVICE_UNWATCH,
            |this: Arc<Self>, _, (args,)| async move {
                this.parts()?.watcher.unwatch(&args.window_key);
                Ok(())
            },
        );
    }

    fn register_lists(to: &mut Registry) {
        to.method(
            DOCKER_SERVICE_CONTAINERS,
            |this: Arc<Self>, _, (args,)| async move {
                let work =
                    |c: Arc<Client>| async move { resources::containers(&c, args.all).await };
                this.parts()?.call(CALL_TIMEOUT, work).await
            },
        );
        to.method(DOCKER_SERVICE_IMAGES, |this: Arc<Self>, _, _| async move {
            let work = |c: Arc<Client>| async move { resources::images(&c).await };
            this.parts()?.call(CALL_TIMEOUT, work).await
        });
        to.method(DOCKER_SERVICE_VOLUMES, |this: Arc<Self>, _, _| async move {
            let work = |c: Arc<Client>| async move { resources::volumes(&c).await };
            this.parts()?.call(CALL_TIMEOUT, work).await
        });
        to.method(
            DOCKER_SERVICE_NETWORKS,
            |this: Arc<Self>, _, _| async move {
                let work = |c: Arc<Client>| async move { resources::networks(&c).await };
                this.parts()?.call(CALL_TIMEOUT, work).await
            },
        );
        to.method(
            DOCKER_SERVICE_INSPECT_CONTAINER,
            |this: Arc<Self>, _, (args,)| async move {
                this.parts()?.inspect_container(&args.id).await
            },
        );
        to.method(
            DOCKER_SERVICE_INSPECT,
            |this: Arc<Self>, _, (args,)| async move { this.parts()?.inspect(args).await },
        );
    }

    fn register_containers(to: &mut Registry) {
        to.method(
            DOCKER_SERVICE_START,
            |this: Arc<Self>, _, (args,)| async move {
                let work = |c: Arc<Client>| async move { actions::start(&c, &args.id).await };
                this.parts()?.act(work).await
            },
        );
        to.method(
            DOCKER_SERVICE_STOP,
            |this: Arc<Self>, _, (args,)| async move {
                let work = |c: Arc<Client>| async move { actions::stop(&c, &args.id).await };
                this.parts()?.act(work).await
            },
        );
        to.method(
            DOCKER_SERVICE_RESTART,
            |this: Arc<Self>, _, (args,)| async move {
                let parts = this.parts()?;
                let work = |c: Arc<Client>| async move {
                    actions::restart(&c, &parts.restarts, &args.id).await
                };
                parts.act(work).await
            },
        );
        to.method(
            DOCKER_SERVICE_CONTAINER_SIZE,
            |this: Arc<Self>, _, (args,)| async move {
                this.parts()?.sizes.container_size(&args.id).await
            },
        );
        to.method(
            DOCKER_SERVICE_CONTAINER_EDIT_SPEC,
            |this: Arc<Self>, _, (args,)| async move {
                let work = |c: Arc<Client>| async move { edit::edit_spec(&c, &args.id).await };
                this.parts()?.call(CALL_TIMEOUT, work).await
            },
        );
        to.method(
            DOCKER_SERVICE_UPDATE_CONTAINER,
            |this: Arc<Self>, _, (args,)| async move { this.parts()?.update(args).await },
        );
        to.method(
            DOCKER_SERVICE_RECREATE_CONTAINER,
            |this: Arc<Self>, _, (args,)| async move { this.parts()?.recreate(args).await },
        );
    }

    fn register_streams(to: &mut Registry) {
        to.method(
            DOCKER_SERVICE_STATS_SUBSCRIBE,
            |this: Arc<Self>, _, (args,)| async move {
                window_key(&args.window_key)?;
                this.parts()?.stats.subscribe(&args.window_key, args.ids);
                Ok(())
            },
        );
        to.method(
            DOCKER_SERVICE_STATS_UNSUBSCRIBE,
            |this: Arc<Self>, _, (args,)| async move {
                this.parts()?.stats.unsubscribe(&args.window_key);
                Ok(())
            },
        );
        to.method(
            DOCKER_SERVICE_LOGS_OPEN,
            |this: Arc<Self>, _, (args,)| async move { this.parts()?.logs.open(args).await },
        );
        to.method(
            DOCKER_SERVICE_LOGS_CLOSE,
            |this: Arc<Self>, _, (args,)| async move {
                this.parts()?.logs.close(&args.stream_id);
                Ok(())
            },
        );
        to.method(
            DOCKER_SERVICE_EXEC_OPEN,
            |this: Arc<Self>, _, (args,)| async move { this.parts()?.execs.open(args).await },
        );
        to.method(
            DOCKER_SERVICE_EXEC_WRITE,
            |this: Arc<Self>, _, (args,)| async move {
                this.parts()?
                    .execs
                    .write(&args.terminal_id, &args.data)
                    .await
            },
        );
        to.method(
            DOCKER_SERVICE_EXEC_RESIZE,
            |this: Arc<Self>, _, (args,)| async move {
                let execs = &this.parts()?.execs;
                execs.resize(&args.terminal_id, args.cols, args.rows).await
            },
        );
        to.method(
            DOCKER_SERVICE_EXEC_CLOSE,
            |this: Arc<Self>, _, (args,)| async move {
                this.parts()?.execs.close(&args.terminal_id)
            },
        );
    }

    fn register_restore(to: &mut Registry) {
        to.method(
            DOCKER_SERVICE_RESTORE_STATE,
            |this: Arc<Self>, _, _| async move { Ok(this.parts()?.restore.state_now().await) },
        );
        to.method(
            DOCKER_SERVICE_RESTORE_CONTAINERS,
            |this: Arc<Self>, _, (args,)| async move { this.parts()?.restore.restore(args).await },
        );
        to.method(
            DOCKER_SERVICE_RESTORE_DISMISS,
            |this: Arc<Self>, _, (args,)| async move {
                this.parts()?.restore.dismiss(&args.engine_id).await
            },
        );
    }
}

impl Service for DockerService {
    fn name(&self) -> &'static str {
        "DockerService"
    }

    fn register(self: Arc<Self>, to: &mut Registry) {
        Self::register_engine(to);
        Self::register_lists(to);
        Self::register_containers(to);
        Self::register_streams(to);
        Self::register_restore(to);
        to.door(DOOR_DOCKER_CONTEXTS, Self::contexts_by_name);
    }

    fn start(self: Arc<Self>, ctx: Ctx) -> BoxFuture<'static, Result<(), ServiceError>> {
        Box::pin(async move {
            let parts = self
                .parts
                .get_or_init(|| Parts::new(ctx, self.db.clone(), &self.options));
            parts.restore.start();
            Ok(())
        })
    }

    /// Restore first, then events, streams and the client.
    fn stop(self: Arc<Self>) -> BoxFuture<'static, ()> {
        Box::pin(async move {
            let Some(parts) = self.parts.get() else {
                return;
            };
            parts.restore.stop();
            parts.watcher.end_all();
            parts.end_streams();
            parts.engine.reset();
        })
    }
}
