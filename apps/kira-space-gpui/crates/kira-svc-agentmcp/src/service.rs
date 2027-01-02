//! The agent server as a service of the backend: it is served from the backend's start to its stop.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use futures_util::FutureExt as _;
use futures_util::future::BoxFuture;
use kira_agent_texts::Source;
use kira_base::sync::lock;
use kira_service::{Ctx, Registry, Service, ServiceError};
use kira_svc_agents::registry::Registry as Providers;
use kira_svc_store::Db;

use crate::finish::OnFinish;
use crate::grants::{Options, Server};
use crate::rows::SqliteGrants;
use crate::tools::{OnCall, OrchestratorTools, SpaceTools};

pub struct Config {
    /// The app's home.
    pub home: PathBuf,
    pub db: Db,
    pub providers: Arc<Providers>,
    pub texts: Arc<dyn Source + Send + Sync>,
    /// The tools behind the server. Without one, no grant that needs it is given.
    pub space: Option<Arc<dyn SpaceTools>>,
    pub orchestrator: Option<Arc<dyn OrchestratorTools>>,
    pub on_finish: Option<OnFinish>,
    pub on_call: Option<OnCall>,
}

pub struct AgentToolsService {
    server: Arc<Server>,
    /// Taken by the start.
    serving: Mutex<Option<BoxFuture<'static, ()>>>,
}

impl AgentToolsService {
    /// Removes the config files a crash left. Reads the database: not for a runtime thread.
    pub fn new(config: Config) -> Self {
        let providers = config.providers;
        let (server, serving) = Server::new(Options {
            dir: config.home.join("ade").join("runs"),
            texts: config.texts,
            space: config.space,
            orchestrator: config.orchestrator,
            on_finish: config.on_finish,
            on_call: config.on_call,
            store: Some(Arc::new(SqliteGrants::new(config.db))),
            providers: Box::new(move |id| providers.get(id)),
        });
        Self {
            server: Arc::new(server),
            serving: Mutex::new(Some(serving.boxed())),
        }
    }

    /// Where launches get their grants. Its calls block.
    pub fn server(&self) -> Arc<Server> {
        Arc::clone(&self.server)
    }
}

impl Service for AgentToolsService {
    fn name(&self) -> &'static str {
        "agent tools"
    }

    fn register(self: Arc<Self>, _: &mut Registry) {}

    fn start(self: Arc<Self>, ctx: Ctx) -> BoxFuture<'static, Result<(), ServiceError>> {
        Box::pin(async move {
            let Some(serving) = lock(&self.serving).take() else {
                return Ok(());
            };
            ctx.spawn("agent tool server", async move {
                serving.await;
                Ok(())
            });
            Ok(())
        })
    }

    fn stop(self: Arc<Self>) -> BoxFuture<'static, ()> {
        Box::pin(async move { self.server.close() })
    }
}
