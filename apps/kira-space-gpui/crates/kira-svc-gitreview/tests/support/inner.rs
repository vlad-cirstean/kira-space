use std::future::Future;

use kira_service::{Ctx, testkit};

/// Runs `test` on a started backend.
pub(crate) fn run<F>(test: impl FnOnce(Ctx) -> F)
where
    F: Future<Output = ()> + Send + 'static,
{
    let (_backend, ctx) = testkit::start(Vec::new()).unwrap();
    testkit::wait(&ctx, test(ctx.clone())).unwrap();
}
