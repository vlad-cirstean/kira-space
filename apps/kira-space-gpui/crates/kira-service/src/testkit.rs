//! What a service's tests need: a started backend and its context.

use kira_base::sync::unpoisoned;
use std::future::Future;
use std::sync::{Arc, Mutex, mpsc};

use futures_util::future::BoxFuture;
use kira_backend::Backend;

use crate::{BuildError, Config, Ctx, Registry, Service, ServiceError};

/// Hands out the context of the backend it starts in.
struct Probe(Mutex<Option<mpsc::Sender<Ctx>>>);

impl Service for Probe {
    fn name(&self) -> &'static str {
        "Probe"
    }

    fn register(self: Arc<Self>, _: &mut Registry) {}

    fn start(self: Arc<Self>, ctx: Ctx) -> BoxFuture<'static, Result<(), ServiceError>> {
        if let Some(to) = unpoisoned(self.0.lock()).take() {
            // A test that stopped waiting has nothing to get.
            to.send(ctx).ok();
        }
        Box::pin(async { Ok(()) })
    }
}

/// A backend of `services`, started, and the context of a service in it.
///
/// # Errors
///
/// When the services do not build or start.
pub fn start(services: Vec<Arc<dyn Service>>) -> Result<(Arc<dyn Backend>, Ctx), BuildError> {
    start_with(Config {
        services,
        ..Config::default()
    })
}

/// [`start`] of a whole configuration, such as one with a data program.
///
/// # Errors
///
/// When the services do not build or start.
pub fn start_with(mut config: Config) -> Result<(Arc<dyn Backend>, Ctx), BuildError> {
    let (to, from) = mpsc::channel();
    config.services.push(Arc::new(Probe(Mutex::new(Some(to)))));
    let backend = crate::start(config)?;
    let ctx = from
        .recv()
        .map_err(|_| BuildError::Runtime("the services did not start".into()))?;
    Ok((backend, ctx))
}

/// Runs `work` on the backend of `ctx` and waits for its result.
///
/// # Errors
///
/// When the work panics.
pub fn wait<T: Send + 'static>(
    ctx: &Ctx,
    work: impl Future<Output = T> + Send + 'static,
) -> Result<T, mpsc::RecvError> {
    let (to, from) = mpsc::channel();
    ctx.spawn("test", async move {
        to.send(work.await).ok();
        Ok(())
    });
    from.recv()
}
