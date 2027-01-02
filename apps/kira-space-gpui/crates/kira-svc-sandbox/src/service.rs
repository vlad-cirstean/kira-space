//! The enforcer as a service of the backend: its proxy and log reader run until the backend stops.

use std::sync::{Arc, Mutex};

use futures_util::FutureExt as _;
use futures_util::future::BoxFuture;
use kira_base::clock::Clock;
use kira_base::sync::lock;
use kira_service::{Ctx, Registry, Service, ServiceError};
use kira_svc_agents::lookup::Environ;
use tokio_util::sync::CancellationToken;

use crate::enforcer::{Enforcer, SystemEnforcer};
use crate::proxy::UserRoute;

pub struct SandboxService {
    enforcer: Arc<dyn Enforcer>,
    stop: CancellationToken,
    /// Taken by the start. `None` for a given enforcer.
    driver: Mutex<Option<BoxFuture<'static, ()>>>,
}

impl SandboxService {
    /// `given` replaces this machine's enforcer, for a test program.
    pub fn new(environ: Environ, clock: Arc<dyn Clock>, given: Option<Arc<dyn Enforcer>>) -> Self {
        let stop = CancellationToken::new();
        let (enforcer, driver) = match given {
            Some(enforcer) => (enforcer, None),
            None => {
                let route = Arc::new(UserRoute::new(Arc::clone(&environ)));
                let (system, driver) = SystemEnforcer::new(environ, clock, route, stop.clone());
                (system as Arc<dyn Enforcer>, Some(driver.boxed()))
            }
        };
        Self {
            enforcer,
            stop,
            driver: Mutex::new(driver),
        }
    }

    pub fn enforcer(&self) -> Arc<dyn Enforcer> {
        Arc::clone(&self.enforcer)
    }
}

impl Service for SandboxService {
    fn name(&self) -> &'static str {
        "agent sandbox"
    }

    fn register(self: Arc<Self>, _: &mut Registry) {}

    fn start(self: Arc<Self>, ctx: Ctx) -> BoxFuture<'static, Result<(), ServiceError>> {
        Box::pin(async move {
            if let Some(driver) = lock(&self.driver).take() {
                ctx.spawn("agent sandbox", async move {
                    driver.await;
                    Ok(())
                });
            }
            Ok(())
        })
    }

    fn stop(self: Arc<Self>) -> BoxFuture<'static, ()> {
        Box::pin(async move { self.stop.cancel() })
    }
}
