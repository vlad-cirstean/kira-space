//! One call shared by every caller that asks for the same key while it runs.

use std::collections::HashMap;
use std::future::Future;
use std::hash::Hash;
use std::sync::{Arc, Mutex};

use futures_util::FutureExt as _;
use futures_util::future::{BoxFuture, Shared};
use kira_backend::guard_future;
use kira_backend::message::WireError;
use kira_base::sync::unpoisoned;
use tokio::sync::oneshot;

use crate::ctx::Ctx;
use crate::error::{ServiceError, codes};

type Answer<T> = Result<T, WireError>;
type Running<K, T> = Arc<Mutex<HashMap<K, Shared<BoxFuture<'static, Answer<T>>>>>>;

/// Nothing is kept after a call ends.
pub struct Flight<K, T> {
    running: Running<K, T>,
}

impl<K, T> Default for Flight<K, T> {
    fn default() -> Self {
        Self {
            running: Arc::default(),
        }
    }
}

fn cancelled() -> ServiceError {
    ServiceError::new(codes::CANCELLED, "shared call: cancelled")
}

impl<K, T> Flight<K, T>
where
    K: Hash + Eq + Clone + Send + 'static,
    T: Clone + Send + Sync + 'static,
{
    /// Starts `work` for `key` unless one runs, and waits for its answer. The work runs on a
    /// detached context: a caller that leaves, or is cancelled, does not end it. A panic in it is
    /// every caller's answer. The cause of a failure is logged and not passed on.
    pub async fn run<W: Future<Output = Result<T, ServiceError>> + Send + 'static>(
        &self,
        ctx: &Ctx,
        name: &'static str,
        key: K,
        work: impl FnOnce(Ctx) -> W + Send + 'static,
    ) -> Result<T, ServiceError> {
        let shared = {
            let mut running = unpoisoned(self.running.lock());
            match running.get(&key) {
                Some(shared) => shared.clone(),
                None => {
                    let detached = ctx.detached();
                    let inner = detached.clone();
                    let work = Box::pin(async move { work(inner).await });
                    let shared = self.start(&detached, name, key.clone(), work);
                    running.insert(key, shared.clone());
                    shared
                }
            }
        };
        tokio::select! {
            answer = shared => answer.map_err(ServiceError::from_wire),
            () = ctx.cancelled() => Err(cancelled()),
        }
    }

    /// Called with the map locked, so the work cannot remove its key before it is in.
    fn start(
        &self,
        detached: &Ctx,
        name: &'static str,
        key: K,
        work: BoxFuture<'static, Result<T, ServiceError>>,
    ) -> Shared<BoxFuture<'static, Answer<T>>> {
        let (done, answer) = oneshot::channel::<Answer<T>>();
        let running = self.running.clone();
        detached.spawn(name, async move {
            let worked = guard_future(name, work).await;
            let answered = worked.and_then(|result| {
                result.map_err(|error| {
                    if let Some(cause) = error.cause() {
                        tracing::warn!(scope = "tasks", task = name, %cause, "shared call failed");
                    }
                    error.into_wire()
                })
            });
            unpoisoned(running.lock()).remove(&key);
            // Every caller may have left.
            done.send(answered).ok();
            Ok(())
        });
        // Only a backend that ends drops the sender.
        answer
            .map(|received| received.unwrap_or_else(|_| Err(cancelled().into_wire())))
            .boxed()
            .shared()
    }
}
