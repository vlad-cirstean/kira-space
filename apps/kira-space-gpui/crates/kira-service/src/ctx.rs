//! What a handler, a task and `start` are given.

use std::fmt::Display;
use std::future::Future;
use std::sync::Arc;

use kira_backend::message::Event;
use kira_backend::{Backend, guard, guard_future};
use tokio::sync::mpsc;
use tokio_util::sync::{CancellationToken, WaitForCancellationFuture};

use crate::backend::Report;
use crate::clock::Clock;
use crate::error::{ServiceError, codes};
use crate::events::Emitter;
use crate::host::{Host, HostSlot};
use crate::runtime::{Running, Spawner};

/// What every context of one backend shares.
pub(crate) struct Shared {
    pub(crate) spawner: Spawner,
    pub(crate) events: async_channel::Sender<Event>,
    pub(crate) host: HostSlot,
    pub(crate) closing: CancellationToken,
    pub(crate) clock: Arc<dyn Clock>,
    pub(crate) running: Running,
    /// The Go program, for [`Ctx::door`].
    pub(crate) program: Option<Arc<dyn Backend>>,
    /// What the shell hears, for [`Ctx::quit`].
    pub(crate) reports: mpsc::UnboundedSender<Report>,
}

/// Cheap to clone. Its token is the owner's: a call's, or a service's.
#[derive(Clone)]
pub struct Ctx {
    pub(crate) shared: Arc<Shared>,
    pub(crate) token: CancellationToken,
}

impl Ctx {
    /// Ends when the owner is cancelled. Watch it around every wait of unknown length: a cancelled
    /// handler is not dropped, so that it can clean up.
    pub fn cancelled(&self) -> WaitForCancellationFuture<'_> {
        self.token.cancelled()
    }

    pub fn is_cancelled(&self) -> bool {
        self.token.is_cancelled()
    }

    /// Cancelled with this one, and on its own.
    pub fn child(&self) -> Self {
        Self {
            shared: self.shared.clone(),
            token: self.token.child_token(),
        }
    }

    /// [`Ctx::child`] with the token that cancels it alone.
    pub fn cancellable(&self) -> (Self, CancellationToken) {
        let child = self.child();
        let token = child.token.clone();
        (child, token)
    }

    /// A context of the backend and of no caller, for work that several callers share. Cancelled
    /// once the backend has stopped.
    pub fn detached(&self) -> Self {
        Self {
            shared: self.shared.clone(),
            token: self.shared.closing.child_token(),
        }
    }

    /// Asks the shell to quit, as the app's quit request does.
    pub fn quit(&self) {
        // It fails only once the backend has stopped.
        self.shared.reports.send(Report::Quit).ok();
    }

    pub fn events(&self) -> Emitter {
        Emitter(self.shared.events.clone())
    }

    pub fn host(&self) -> Host<'_> {
        Host {
            slot: &self.shared.host,
            cancelled: &self.token,
            closing: &self.shared.closing,
        }
    }

    pub fn clock(&self) -> &dyn Clock {
        self.shared.clock.as_ref()
    }

    /// Runs `work` where it may block: files, SQLite, long computing. It runs to its end even when
    /// the caller stops waiting.
    pub fn blocking<T: Send + 'static>(
        &self,
        work: impl FnOnce() -> T + Send + 'static,
    ) -> impl Future<Output = Result<T, ServiceError>> + Send + 'static {
        let running = self
            .shared
            .spawner
            .blocking(|| guard("blocking work", work));
        async {
            match running.await {
                Ok(done) => done.map_err(ServiceError::from_wire),
                // Only a backend that ends drops it.
                Err(_) => Err(ServiceError::new(
                    codes::CANCELLED,
                    "blocking work: cancelled",
                )),
            }
        }
    }

    /// Starts a task. A stop waits for it, so it watches the token of the context it took. A
    /// failure or a panic is logged and ends this task only.
    pub fn spawn(
        &self,
        name: &'static str,
        work: impl Future<Output = Result<(), ServiceError>> + Send + 'static,
    ) {
        self.run(name, false, work);
    }

    /// [`Ctx::spawn`] of a task the service cannot do without: its end by failure is an error in
    /// the log. It is not started again.
    pub fn spawn_essential(
        &self,
        name: &'static str,
        work: impl Future<Output = Result<(), ServiceError>> + Send + 'static,
    ) {
        self.run(name, true, work);
    }

    /// A task that drives `run`, such as a folder watch. A cancel calls `stop`, and `run` then
    /// ends by itself.
    pub fn spawn_until_cancelled(
        &self,
        name: &'static str,
        run: impl Future<Output = ()> + Send + 'static,
        stop: impl FnOnce() + Send + 'static,
    ) {
        let ctx = self.clone();
        self.spawn(name, async move {
            let mut run = std::pin::pin!(run);
            tokio::select! {
                () = &mut run => {}
                () = ctx.cancelled() => {
                    stop();
                    run.await;
                }
            }
            Ok(())
        });
    }

    fn run(
        &self,
        name: &'static str,
        essential: bool,
        work: impl Future<Output = Result<(), ServiceError>> + Send + 'static,
    ) {
        let entry = self.shared.running.enter(name);
        self.shared.spawner.task(async move {
            let _entry = entry;
            match guard_future(name, work).await {
                Ok(Ok(())) => {}
                Ok(Err(error)) => failed(name, essential, &error.code, &error.cause()),
                // The panic hook logs the place; the text may hold values.
                Err(_) => tracing::error!(scope = "tasks", task = name, essential, "task panicked"),
            }
        });
    }
}

fn failed(
    task: &str,
    essential: bool,
    code: &str,
    cause: &Option<&(dyn std::error::Error + Send + Sync)>,
) {
    let cause: Option<&dyn Display> = cause.as_ref().map(|cause| cause as &dyn Display);
    let cause = cause.map(ToString::to_string).unwrap_or_default();
    if essential {
        tracing::error!(scope = "tasks", task, code, cause, "essential task failed");
    } else {
        tracing::warn!(scope = "tasks", task, code, cause, "task failed");
    }
}
