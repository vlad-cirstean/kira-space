//! Delayed and repeating work. The task lives in its owner and dies with it.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{Context, Task};

type Run<V> = Box<dyn FnOnce(&mut V, &mut Context<V>)>;

struct Pending<V> {
    run: Run<V>,
    /// When the first call of this burst came.
    since: Instant,
}

/// Runs the latest call once, after `delay` without another one, and at the latest `max_wait` after
/// the first.
pub struct Debounce<V: 'static> {
    delay: Duration,
    max_wait: Option<Duration>,
    pending: Rc<RefCell<Option<Pending<V>>>>,
    timer: Option<Task<()>>,
}

impl<V: 'static> Debounce<V> {
    pub fn new(delay: Duration) -> Self {
        Self {
            delay,
            max_wait: None,
            pending: Rc::default(),
            timer: None,
        }
    }

    #[must_use]
    pub fn max_wait(mut self, max_wait: Duration) -> Self {
        self.max_wait = Some(max_wait);
        self
    }

    /// Replaces what waits with `run`.
    pub fn call(
        &mut self,
        cx: &mut Context<V>,
        run: impl FnOnce(&mut V, &mut Context<V>) + 'static,
    ) {
        let now = cx.background_executor().now();
        let since = self.pending.borrow().as_ref().map_or(now, |p| p.since);
        let wait = self.max_wait.map_or(self.delay, |max| {
            self.delay
                .min(max.saturating_sub(now.duration_since(since)))
        });
        *self.pending.borrow_mut() = Some(Pending {
            run: Box::new(run),
            since,
        });
        let pending = self.pending.clone();
        self.timer = Some(cx.spawn(async move |owner, cx| {
            cx.background_executor().timer(wait).await;
            // A dropped owner has nothing left to run.
            owner
                .update(cx, |owner, cx| {
                    let due = pending.borrow_mut().take();
                    if let Some(due) = due {
                        (due.run)(owner, cx);
                    }
                })
                .ok();
        }));
    }

    /// Takes what waits, for the caller to run now.
    pub fn flush(&mut self) -> Option<Run<V>> {
        self.timer = None;
        self.pending.borrow_mut().take().map(|p| p.run)
    }

    /// Drops what waits.
    pub fn cancel(&mut self) {
        self.flush();
    }
}

/// Runs `tick` every `period` while it is held.
pub struct Interval {
    _task: Task<()>,
}

impl Interval {
    pub fn new<V: 'static>(
        period: Duration,
        cx: &mut Context<V>,
        mut tick: impl FnMut(&mut V, &mut Context<V>) + 'static,
    ) -> Self {
        let task = cx.spawn(async move |owner, cx| {
            loop {
                cx.background_executor().timer(period).await;
                if owner.update(cx, |owner, cx| tick(owner, cx)).is_err() {
                    break;
                }
            }
        });
        Self { _task: task }
    }
}
