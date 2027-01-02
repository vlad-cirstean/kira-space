//! Work a caller that leaves does not stop half way.

use std::future::Future;

use kira_service::{Ctx, ServiceError, codes};
use tokio::sync::oneshot;

/// Runs `work` as a task of the backend, which a stop waits for, and gives its answer.
pub(crate) async fn to_its_end<T: Send + 'static>(
    ctx: &Ctx,
    name: &'static str,
    work: impl Future<Output = Result<T, ServiceError>> + Send + 'static,
) -> Result<T, ServiceError> {
    let (done, answer) = oneshot::channel();
    ctx.detached().spawn(name, async move {
        // A caller that left has nothing to get.
        done.send(work.await).ok();
        Ok(())
    });
    answer
        .await
        .map_err(|_| ServiceError::new(codes::INTERNAL, format!("{name}: did not finish")))?
}
