//! Row writes of the windows, one at a time in the order asked, so that an answer given after them
//! sees them.

use kira_base::sync::lock;
use kira_service::{BoxFuture, Ctx, ServiceError};
use std::future::Future;
use std::sync::Mutex;
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};
use tokio::sync::oneshot;

type Job = BoxFuture<'static, ()>;

pub(crate) struct Lane {
    jobs: UnboundedSender<Job>,
    queued: Mutex<Option<UnboundedReceiver<Job>>>,
}

impl Lane {
    pub(crate) fn new() -> Self {
        let (jobs, queued) = mpsc::unbounded_channel();
        Self {
            jobs,
            queued: Mutex::new(Some(queued)),
        }
    }

    pub(crate) fn push(&self, job: impl Future<Output = ()> + Send + 'static) {
        // It fails only once the lane has ended with the backend.
        self.jobs.send(Box::pin(job)).ok();
    }

    /// Ends once every job queued before it has run.
    pub(crate) fn sync(&self) -> impl Future<Output = ()> + Send + 'static {
        let (done, wait) = oneshot::channel();
        self.push(async move {
            done.send(()).ok();
        });
        async {
            // A lane that ended runs nothing more.
            wait.await.ok();
        }
    }

    /// Starts the lane, once.
    pub(crate) fn run(&self, ctx: &Ctx) {
        let Some(mut jobs) = lock(&self.queued).take() else {
            return;
        };
        let lane = ctx.clone();
        ctx.spawn_essential("window rows", async move {
            loop {
                let job = tokio::select! {
                    biased;
                    job = jobs.recv() => job,
                    () = lane.cancelled() => return Ok::<(), ServiceError>(()),
                };
                let Some(job) = job else { return Ok(()) };
                job.await;
            }
        });
    }
}
