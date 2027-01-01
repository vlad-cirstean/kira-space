//! Runs once a burst of calls goes quiet, capped so that a steady stream cannot defer it forever.

use std::future::{Future, pending};
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use tokio::sync::{mpsc, watch};
use tokio::time::{Sleep, sleep};

type Timer = Pin<Box<Sleep>>;

async fn elapsed(timer: &mut Option<Timer>) {
    match timer {
        Some(timer) => timer.as_mut().await,
        None => pending().await,
    }
}

async fn first_of(one: &mut Option<Timer>, other: &mut Option<Timer>) {
    tokio::select! {
        () = elapsed(one) => {}
        () = elapsed(other) => {}
    }
}

async fn finish<R: Future>(run: &mut Option<Pin<Box<R>>>) {
    match run {
        Some(run) => {
            run.as_mut().await;
        }
        None => pending().await,
    }
}

pub struct Debouncer {
    /// `false` stops.
    calls: mpsc::UnboundedSender<bool>,
    stopped: Arc<AtomicBool>,
    /// Closes when the future ends.
    ended: watch::Receiver<()>,
}

impl Debouncer {
    /// `max_wait` zero is no cap. The caller spawns the returned future; `run` runs in it, never
    /// twice at once.
    pub fn new<F, R>(
        quiet: Duration,
        max_wait: Duration,
        mut run: F,
    ) -> (Self, impl Future<Output = ()>)
    where
        F: FnMut() -> R,
        R: Future<Output = ()>,
    {
        let (calls, mut inbox) = mpsc::unbounded_channel::<bool>();
        let stopped = Arc::new(AtomicBool::new(false));
        let (alive, ended) = watch::channel(());
        let halt = Arc::clone(&stopped);
        let future = async move {
            let _alive = alive;
            // The wait after the last call, and the cap from the first call of the burst.
            let mut idle: Option<Timer> = None;
            let mut cap: Option<Timer> = None;
            // Calls are taken while a run is under way, so their waits start when they are made.
            let mut running: Option<Pin<Box<R>>> = None;
            loop {
                tokio::select! {
                    call = inbox.recv() => {
                        if call != Some(true) {
                            break;
                        }
                        idle = Some(Box::pin(sleep(quiet)));
                        if !max_wait.is_zero() && cap.is_none() {
                            cap = Some(Box::pin(sleep(max_wait)));
                        }
                    }
                    () = first_of(&mut idle, &mut cap), if running.is_none() && idle.is_some() => {
                        (idle, cap) = (None, None);
                        if halt.load(Ordering::SeqCst) {
                            break;
                        }
                        running = Some(Box::pin(run()));
                    }
                    () = finish(&mut running), if running.is_some() => running = None,
                }
            }
            if let Some(run) = running {
                run.await;
            }
        };
        (
            Self {
                calls,
                stopped,
                ended,
            },
            future,
        )
    }

    /// (Re)arms the wait; nothing after [`Debouncer::stop`].
    pub fn schedule(&self) {
        if !self.stopped.load(Ordering::SeqCst) {
            // Fails once the future is gone, when there is nothing to run.
            if self.calls.send(true).is_err() {
                tracing::trace!(scope = "fswatch", "debouncer ended");
            }
        }
    }

    /// Nothing runs after this returns; a run in progress is waited for.
    pub async fn stop(&self) {
        self.stopped.store(true, Ordering::SeqCst);
        if self.calls.send(false).is_err() {
            return;
        }
        let mut ended = self.ended.clone();
        // An error is the sender gone, which is the end waited for.
        while ended.changed().await.is_ok() {}
    }
}

#[cfg(test)]
mod tests;
