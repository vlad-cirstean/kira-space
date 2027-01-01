//! The one place the daemon builds its runtime, starts tasks and starts threads.

use std::future::Future;
use std::io;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::thread;

use tokio::runtime::{Builder, Handle, Runtime};
use tokio::sync::oneshot;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;

const WORKERS: usize = 2;

/// Threads of [`thread`] that still run.
static THREADS: AtomicUsize = AtomicUsize::new(0);

struct Counted;

impl Drop for Counted {
    fn drop(&mut self) {
        THREADS.fetch_sub(1, Ordering::Relaxed);
    }
}

/// Tasks of the current runtime plus the threads of [`thread`]: what a leak check watches. Call
/// it inside a runtime.
pub fn alive() -> usize {
    Handle::current().metrics().num_alive_tasks() + THREADS.load(Ordering::Relaxed)
}

pub fn build() -> io::Result<Runtime> {
    Builder::new_multi_thread()
        .worker_threads(WORKERS)
        .thread_name("runner")
        .enable_all()
        .build()
}

/// Starts tracked work. A task ends by [`Spawner::token`]; nothing is aborted. Clones share both.
#[derive(Clone)]
pub struct Spawner {
    handle: Handle,
    tasks: TaskTracker,
    stop: CancellationToken,
}

impl Spawner {
    pub fn new(handle: Handle) -> Self {
        Self {
            handle,
            tasks: TaskTracker::new(),
            stop: CancellationToken::new(),
        }
    }

    pub fn token(&self) -> &CancellationToken {
        &self.stop
    }

    pub fn spawn(&self, work: impl Future<Output = ()> + Send + 'static) {
        self.tasks.spawn_on(work, &self.handle);
    }

    /// Work that blocks for a bounded time. A wait for disk space goes on a [`thread`].
    pub fn blocking<T: Send + 'static>(
        &self,
        work: impl FnOnce() -> T + Send + 'static,
    ) -> JoinHandle<T> {
        self.tasks.spawn_blocking_on(work, &self.handle)
    }

    /// Cancels the token and waits until every task ended.
    pub async fn stop(&self) {
        self.stop.cancel();
        self.tasks.close();
        self.tasks.wait().await;
    }
}

/// A thread of its own, for work that may block with no bound: one session's journal.
pub fn thread(
    name: &str,
    work: impl FnOnce() + Send + 'static,
) -> io::Result<thread::JoinHandle<()>> {
    THREADS.fetch_add(1, Ordering::Relaxed);
    let counted = Counted;
    thread::Builder::new().name(name.to_owned()).spawn(move || {
        let _counted = counted;
        work();
    })
}

type Job = Box<dyn FnOnce() + Send>;

/// The one thread that starts children.
///
/// Linux sends the parent-death signal when the *thread* that started a child ends, not the
/// process. So no child starts on a runtime worker or a blocking pool thread, and the owner keeps
/// this value for as long as any child lives: dropping it ends the thread.
pub struct Starter {
    jobs: mpsc::Sender<Job>,
}

impl Starter {
    /// `runtime` is entered on the thread, so a start may register with its reactor.
    pub fn new(runtime: Handle) -> io::Result<Self> {
        let (jobs, queue) = mpsc::channel::<Job>();
        thread("runner-start", move || {
            let _entered = runtime.enter();
            for job in queue {
                // A panic that ended this thread would kill every child with it. The caller sees
                // it as an error: the job's answer channel drops.
                drop(catch_unwind(AssertUnwindSafe(job)));
            }
        })?;
        Ok(Self { jobs })
    }

    pub async fn run<T: Send + 'static>(
        &self,
        start: impl FnOnce() -> T + Send + 'static,
    ) -> io::Result<T> {
        let (answer, done) = oneshot::channel();
        let job: Job = Box::new(move || drop(answer.send(start())));
        self.jobs
            .send(job)
            .map_err(|_| io::Error::other("start thread is gone"))?;
        done.await
            .map_err(|_| io::Error::other("start of a child failed"))
    }
}
