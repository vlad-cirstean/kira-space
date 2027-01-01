//! Storing runs on one task, in order. A full queue drops the job and never blocks a caller.

use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use kira_base::clock::Clock;
use kira_service::{Ctx, ServiceError};
use kira_svc_store::Db;
use kira_wire::oplog::Record;
use tokio::sync::{mpsc, oneshot};

use crate::store;

const QUEUED: usize = 1024;
const WARN_EVERY: Duration = Duration::from_secs(60);

pub(crate) enum Job {
    Upsert(Box<Record>),
    /// The age and count bounds of the rows that are no database operations.
    Prune,
    /// Database operation rows older than the given days, and beyond their own cap.
    PruneDb(i64),
    /// Rows lose the id of connections that are gone.
    ForgetConnections(Vec<String>),
}

struct Ends {
    to: Option<mpsc::Sender<Job>>,
    from: Option<mpsc::Receiver<Job>>,
    dropped: u64,
    warned: Option<Instant>,
}

pub(crate) struct Queue(Mutex<Ends>);

impl Queue {
    /// Jobs submitted before the task runs wait for it.
    pub(crate) fn new() -> Self {
        let (to, from) = mpsc::channel(QUEUED);
        Self(Mutex::new(Ends {
            to: Some(to),
            from: Some(from),
            dropped: 0,
            warned: None,
        }))
    }

    fn ends(&self) -> std::sync::MutexGuard<'_, Ends> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn submit(&self, job: Job, clock: &dyn Clock) {
        let mut ends = self.ends();
        let full = ends
            .to
            .as_ref()
            .is_some_and(|to| matches!(to.try_send(job), Err(mpsc::error::TrySendError::Full(_))));
        if !full {
            return;
        }
        ends.dropped += 1;
        let now = clock.instant();
        if ends
            .warned
            .is_none_or(|at| now.saturating_duration_since(at) > WARN_EVERY)
        {
            ends.warned = Some(now);
            tracing::warn!(
                scope = "oplog",
                dropped = ends.dropped,
                "oplog: write queue full, dropping"
            );
        }
    }

    /// Takes no more jobs; the task ends once it has run those waiting.
    pub(crate) fn close(&self) {
        self.ends().to = None;
    }

    pub(crate) fn take(&self) -> Option<mpsc::Receiver<Job>> {
        self.ends().from.take()
    }
}

pub(crate) async fn run(
    db: Db,
    ctx: Ctx,
    mut jobs: mpsc::Receiver<Job>,
    done: oneshot::Sender<()>,
) -> Result<(), ServiceError> {
    loop {
        let job = tokio::select! {
            biased;
            job = jobs.recv() => job,
            // A stop that gave up on this service still ends the task.
            () = ctx.cancelled() => {
                jobs.close();
                jobs.recv().await
            }
        };
        let Some(job) = job else { break };
        perform(&db, &ctx, job).await;
    }
    // Nobody waits for it when the stop gave up.
    done.send(()).ok();
    Ok(())
}

async fn perform(db: &Db, ctx: &Ctx, job: Job) {
    let now = ctx.clock().now();
    let (what, result) = match job {
        Job::Upsert(record) => (
            "oplog: persist",
            db.write(ctx, move |tx| store::upsert(tx, &record)).await,
        ),
        Job::Prune => (
            "oplog: prune",
            db.write(ctx, move |tx| store::prune(tx, &now)).await,
        ),
        Job::PruneDb(days) => (
            "db op prune failed",
            db.write(ctx, move |tx| store::prune_db(tx, &now, days))
                .await,
        ),
        Job::ForgetConnections(ids) => (
            "oplog: forget connections",
            db.write(ctx, move |tx| store::forget_connections(tx, &ids))
                .await,
        ),
    };
    if let Err(error) = result {
        tracing::warn!(scope = "oplog", err = error.message, "{what}");
    }
}
