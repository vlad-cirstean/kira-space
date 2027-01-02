//! Runs of one pass that a burst of requests folds into at most two.

use std::sync::{Arc, Mutex};

use kira_base::sync::lock;
use kira_service::Ctx;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum State {
    #[default]
    Idle,
    Running,
    /// Running, with one more pass wanted after this one.
    Queued,
}

#[derive(Default)]
pub(crate) struct Coalesce(Mutex<State>);

impl Coalesce {
    /// Never blocks. A request during a pass gives one more pass after it.
    pub(crate) fn request<F>(
        self: &Arc<Self>,
        ctx: &Ctx,
        name: &'static str,
        pass: impl Fn(Ctx) -> F + Send + 'static,
    ) where
        F: Future<Output = ()> + Send,
    {
        {
            let mut state = lock(&self.0);
            if *state != State::Idle {
                *state = State::Queued;
                return;
            }
            *state = State::Running;
        }
        let (this, work) = (self.clone(), ctx.clone());
        ctx.spawn(name, async move {
            loop {
                *lock(&this.0) = State::Running;
                pass(work.clone()).await;
                let mut state = lock(&this.0);
                if *state != State::Queued || work.is_cancelled() {
                    *state = State::Idle;
                    return Ok(());
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    use kira_service::testkit::start;
    use tokio::sync::Semaphore;

    use super::*;

    fn settle(what: &str, done: impl Fn() -> bool) {
        // Five seconds of polls at least.
        for _ in 0..1000 {
            if done() {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("{what}");
    }

    #[test]
    fn a_burst_during_a_pass_gives_one_follow_up() {
        let (_backend, ctx) = start(Vec::new()).expect("backend");
        let coalesce = Arc::new(Coalesce::default());
        let passes = Arc::new(AtomicUsize::new(0));
        let release = Arc::new(Semaphore::new(0));
        let request = || {
            let (passes, release) = (passes.clone(), release.clone());
            coalesce.request(&ctx, "refresh", move |_| {
                let (passes, release) = (passes.clone(), release.clone());
                async move {
                    passes.fetch_add(1, Ordering::SeqCst);
                    drop(release.acquire().await);
                }
            });
        };
        request();
        settle("the first pass starts", || {
            passes.load(Ordering::SeqCst) == 1
        });
        for _ in 0..50 {
            request();
        }
        release.close();
        settle("the loop ends", || *lock(&coalesce.0) == State::Idle);
        assert_eq!(passes.load(Ordering::SeqCst), 2);
    }
}
