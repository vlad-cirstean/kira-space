//! A connected client, for the tests that call the engine without a service.

use std::future::Future;

use kira_svc_docker::engine::{CliContext, Client, Env, resolve};

/// Runs `work` with a client connected as `env` says.
pub(crate) fn with_client<T, F>(env: Env, work: impl FnOnce(Client, Env) -> F + Send + 'static) -> T
where
    T: Send + 'static,
    F: Future<Output = T> + Send,
{
    let (_backend, ctx) = kira_service::testkit::start(Vec::new()).unwrap();
    let inner = ctx.clone();
    kira_service::testkit::wait(&ctx, async move {
        let resolved = resolve(&env, "", &CliContext::default()).await.unwrap();
        let client = Client::connect(&inner, &env, resolved).await.unwrap();
        work(client, env).await
    })
    .unwrap()
}
