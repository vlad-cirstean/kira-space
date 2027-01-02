//! The hub as a service of the backend: its endpoints listen from the backend's start to its stop.

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use futures_util::future::BoxFuture;
use kira_process::{env_value, own_env};
use kira_service::{Ctx, Registry, Service, ServiceError};
use kira_svc_agents::headless::RateLimits;
use kira_svc_agents::provider::HookEvent;
use kira_svc_agents::registry::Registry as Providers;

use crate::delivery::{Answerer, Events, Usage};
use crate::hub::{Hub, Options};

pub struct Config {
    pub providers: Arc<Providers>,
    /// As [`Options::dir`].
    pub dir: Option<PathBuf>,
    pub status_line: Arc<dyn Fn() -> bool + Send + Sync>,
    pub answerer: Arc<dyn Answerer>,
    pub events: Arc<dyn Events>,
    pub usage: Arc<dyn Usage>,
}

/// Takes what no handler is given for yet: nothing is answered, and events and usage are dropped.
pub struct Unheard;

impl Answerer for Unheard {}

impl Events for Unheard {
    fn event(&self, _: HookEvent) -> BoxFuture<'_, ()> {
        Box::pin(async {})
    }
}

impl Usage for Unheard {
    fn usage(&self, _: &str, _: RateLimits) {}
}

pub struct HooksService {
    config: Config,
    hub: OnceLock<Arc<Hub>>,
}

impl HooksService {
    pub fn new(config: Config) -> Self {
        Self {
            config,
            hub: OnceLock::new(),
        }
    }

    /// Where launches and runners take their hooks from; `None` before the start.
    pub fn hub(&self) -> Option<Arc<Hub>> {
        self.hub.get().map(Arc::clone)
    }
}

impl Service for HooksService {
    fn name(&self) -> &'static str {
        "agent hooks"
    }

    fn register(self: Arc<Self>, _: &mut Registry) {}

    fn start(self: Arc<Self>, ctx: Ctx) -> BoxFuture<'static, Result<(), ServiceError>> {
        Box::pin(async move {
            let config = &self.config;
            let options = Options {
                providers: Arc::clone(&config.providers),
                dir: config.dir.clone(),
                path: env_value(&own_env(), "PATH").map(ToOwned::to_owned),
                status_line: Arc::clone(&config.status_line),
                answerer: Arc::clone(&config.answerer),
                events: Arc::clone(&config.events),
                usage: Arc::clone(&config.usage),
            };
            let (hub, driver) = ctx.blocking(move || Hub::start(options)).await?;
            // One start per service.
            self.hub.set(Arc::new(hub)).ok();
            ctx.spawn("agent hooks", async move {
                driver.await;
                Ok(())
            });
            Ok(())
        })
    }

    fn stop(self: Arc<Self>) -> BoxFuture<'static, ()> {
        Box::pin(async move {
            if let Some(hub) = self.hub.get() {
                hub.close().await;
            }
        })
    }
}
