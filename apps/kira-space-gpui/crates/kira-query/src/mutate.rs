//! Writes: pending flag, optimistic value, rollback, keys to invalidate.

use std::sync::{Arc, Mutex, PoisonError};

use gpui::{App, AppContext as _, Context, Entity, Subscription};
use kira_backend::CallError;
use kira_wire::Method;
use serde::Serialize;
use serde::de::DeserializeOwned;
use swr_core::{MutateOptions, Segment};

use crate::client::Client;
use crate::key::{Key, Prefix};

/// What a view renders while a write runs.
pub struct Status {
    in_flight: usize,
    /// The last failure; cleared when the next write starts, not by another write's success.
    pub error: Option<CallError>,
}

impl Status {
    pub fn pending(&self) -> bool {
        self.in_flight > 0
    }
}

/// A value shown at once under `key`, until the write answers. A failed write restores what was
/// there, unless something else wrote in between.
pub struct Optimistic<T> {
    segments: Vec<Segment>,
    value: T,
}

impl<T> Optimistic<T> {
    pub fn new<A>(key: &Key<A, T>, value: T) -> Self {
        Self {
            segments: key.segments(),
            value,
        }
    }
}

/// How one write runs.
#[derive(Default)]
pub struct Write {
    /// Marked stale once the write succeeded; those with a reader are fetched again.
    pub invalidate: Vec<Prefix>,
    /// Start although another write of this mutation is pending. Off by default: the second call
    /// is refused.
    pub overlap: bool,
}

/// One kind of write of a view, with its pending flag.
pub struct Mutation {
    status: Entity<Status>,
}

impl Mutation {
    pub fn new(cx: &mut App) -> Self {
        Self {
            status: cx.new(|_| Status {
                in_flight: 0,
                error: None,
            }),
        }
    }

    pub fn status<'a>(&'a self, cx: &'a App) -> &'a Status {
        self.status.read(cx)
    }

    /// Renders `V` again on every change.
    pub fn observe<V: 'static>(&self, cx: &mut Context<V>) -> Subscription {
        cx.observe(&self.status, |_, _, cx| cx.notify())
    }

    /// Calls `method`, then `done` with its answer. `false`: refused, a write is pending and
    /// `write.overlap` is off; `done` does not run.
    pub fn run<A, R>(
        &self,
        method: Method<A, R>,
        args: A,
        write: Write,
        done: impl FnOnce(Result<R, CallError>, &mut App) + 'static,
        cx: &mut App,
    ) -> bool
    where
        A: Serialize,
        R: DeserializeOwned + Send + 'static,
    {
        self.start(method, args, None::<Optimistic<()>>, write, done, cx)
    }

    /// [`Mutation::run`] that shows `optimistic` first.
    pub fn run_optimistic<A, R, T>(
        &self,
        method: Method<A, R>,
        args: A,
        optimistic: Optimistic<T>,
        write: Write,
        done: impl FnOnce(Result<R, CallError>, &mut App) + 'static,
        cx: &mut App,
    ) -> bool
    where
        A: Serialize,
        R: DeserializeOwned + Send + 'static,
        T: PartialEq + Send + Sync + 'static,
    {
        self.start(method, args, Some(optimistic), write, done, cx)
    }

    fn start<A, R, T>(
        &self,
        method: Method<A, R>,
        args: A,
        optimistic: Option<Optimistic<T>>,
        write: Write,
        done: impl FnOnce(Result<R, CallError>, &mut App) + 'static,
        cx: &mut App,
    ) -> bool
    where
        A: Serialize,
        R: DeserializeOwned + Send + 'static,
        T: Send + Sync + 'static,
    {
        let admitted = self.status.update(cx, |status, cx| {
            if status.in_flight > 0 && !write.overlap {
                return false;
            }
            status.in_flight += 1;
            status.error = None;
            cx.notify();
            true
        });
        if !admitted {
            return false;
        }
        let client = cx.global::<Client>();
        let swr = client.swr.clone();
        let call = client.backend.call(method, args);
        let status = self.status.downgrade();
        cx.spawn(async move |cx| {
            let answer = Arc::new(Mutex::new(None));
            let slot = answer.clone();
            let write_call = async move {
                let value = call.await;
                let outcome = value.as_ref().map(|_| None::<T>).map_err(Clone::clone);
                *slot.lock().unwrap_or_else(PoisonError::into_inner) = Some(value);
                outcome
            };
            if let Some(optimistic) = optimistic {
                let options = MutateOptions {
                    optimistic: Some(optimistic.value),
                    populate: false,
                    ..MutateOptions::default()
                };
                swr.mutate::<_, T, CallError, _>(optimistic.segments, options, write_call)
                    .await
                    .ok();
            } else {
                write_call.await.ok();
            }
            let result = answer
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .take()
                .unwrap_or_else(|| Err(CallError::Decode("the write was dropped".into())));
            cx.update(|cx| {
                if result.is_ok() {
                    for prefix in &write.invalidate {
                        swr.invalidate(prefix.segments());
                    }
                }
                status
                    .update(cx, |status, cx| {
                        status.in_flight -= 1;
                        if let Err(error) = &result {
                            status.error = Some(error.clone());
                        }
                        cx.notify();
                    })
                    .ok();
                done(result, cx);
            });
        })
        .detach();
        true
    }
}
