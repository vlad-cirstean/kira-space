//! Delayed and repeating work. The task lives in its owner and dies with it.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{AnyWindowHandle, Context, Task};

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
        self.call_after(self.delay, cx, run);
    }

    /// Like `call`, with a delay for this call alone.
    pub fn call_after(
        &mut self,
        delay: Duration,
        cx: &mut Context<V>,
        run: impl FnOnce(&mut V, &mut Context<V>) + 'static,
    ) {
        let now = cx.background_executor().now();
        let since = self.pending.borrow().as_ref().map_or(now, |p| p.since);
        let wait = self.max_wait.map_or(delay, |max| {
            delay.min(max.saturating_sub(now.duration_since(since)))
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

    /// An `Interval` that skips its ticks while `window` presents no frames (minimised, covered,
    /// or closed). For work a window out of sight must not do, such as polling.
    pub fn while_shown<V: 'static>(
        period: Duration,
        window: AnyWindowHandle,
        cx: &mut Context<V>,
        mut tick: impl FnMut(&mut V, &mut Context<V>) + 'static,
    ) -> Self {
        Self::new(period, cx, move |owner, cx| {
            let shown = window.update(cx, |_, window, _| window.is_visible());
            if shown.unwrap_or(false) {
                tick(owner, cx);
            }
        })
    }
}

/// Keeps `tick` redrawing `V` every `period` while `running`.
pub fn redraw_while<V: 'static>(
    tick: &mut Option<Interval>,
    running: bool,
    period: Duration,
    cx: &mut Context<V>,
) {
    if !running {
        *tick = None;
    } else if tick.is_none() {
        *tick = Some(Interval::new(period, cx, |_, cx| cx.notify()));
    }
}

/// `redraw_while` once a second, for an elapsed time or a countdown.
pub fn each_second<V: 'static>(tick: &mut Option<Interval>, running: bool, cx: &mut Context<V>) {
    redraw_while(tick, running, Duration::from_secs(1), cx);
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use gpui::{
        AppContext as _, Context, Empty, Entity, IntoElement, Render, TestAppContext, Window,
        WindowVisibility,
    };

    use super::{Debounce, Interval};

    struct Owner {
        debounce: Debounce<Owner>,
        last: u32,
        runs: u32,
        ticks: u32,
        interval: Option<Interval>,
    }

    fn owner(cx: &mut TestAppContext, debounce: Debounce<Owner>) -> Entity<Owner> {
        cx.new(|_| Owner {
            debounce,
            last: 0,
            runs: 0,
            ticks: 0,
            interval: None,
        })
    }

    fn call(cx: &mut TestAppContext, owner: &Entity<Owner>, value: u32) {
        owner.update(cx, |owner, cx| {
            owner
                .debounce
                .call(cx, move |owner: &mut Owner, _: &mut Context<Owner>| {
                    owner.last = value;
                    owner.runs += 1;
                });
        });
    }

    fn wait(cx: &mut TestAppContext, millis: u64) {
        cx.executor().advance_clock(Duration::from_millis(millis));
        cx.run_until_parked();
    }

    #[gpui::test]
    fn runs_the_latest_call_once_after_quiet(cx: &mut TestAppContext) {
        let owner = owner(cx, Debounce::new(Duration::from_millis(100)));
        call(cx, &owner, 1);
        wait(cx, 60);
        call(cx, &owner, 2);
        wait(cx, 60);
        assert_eq!(owner.read_with(cx, |o, _| o.runs), 0);
        wait(cx, 60);
        assert_eq!(owner.read_with(cx, |o, _| (o.runs, o.last)), (1, 2));
    }

    #[gpui::test]
    fn max_wait_ends_a_burst_that_never_goes_quiet(cx: &mut TestAppContext) {
        let debounce =
            Debounce::new(Duration::from_millis(100)).max_wait(Duration::from_millis(250));
        let owner = owner(cx, debounce);
        for value in 1..=4 {
            call(cx, &owner, value);
            wait(cx, 70);
        }
        assert_eq!(owner.read_with(cx, |o, _| (o.runs, o.last)), (1, 4));
    }

    #[gpui::test]
    fn flush_hands_back_the_call_and_cancel_drops_it(cx: &mut TestAppContext) {
        let owner = owner(cx, Debounce::new(Duration::from_millis(100)));
        call(cx, &owner, 7);
        let run = owner.update(cx, |o, _| o.debounce.flush());
        assert!(run.is_some());
        wait(cx, 200);
        assert_eq!(owner.read_with(cx, |o, _| o.runs), 0);
        call(cx, &owner, 8);
        owner.update(cx, |o, _| o.debounce.cancel());
        wait(cx, 200);
        assert_eq!(owner.read_with(cx, |o, _| o.runs), 0);
    }

    #[gpui::test]
    fn interval_ticks_until_its_holder_lets_go(cx: &mut TestAppContext) {
        let owner = owner(cx, Debounce::new(Duration::from_millis(100)));
        owner.update(cx, |owner, cx| {
            owner.interval = Some(Interval::new(Duration::from_millis(50), cx, |o, _| {
                o.ticks += 1
            }));
        });
        wait(cx, 160);
        assert_eq!(owner.read_with(cx, |o, _| o.ticks), 3);
        owner.update(cx, |o, _| o.interval = None);
        wait(cx, 200);
        assert_eq!(owner.read_with(cx, |o, _| o.ticks), 3);
    }

    struct Blank;

    impl Render for Blank {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            Empty
        }
    }

    #[gpui::test]
    fn interval_while_shown_skips_a_hidden_window(cx: &mut TestAppContext) {
        let owner = owner(cx, Debounce::new(Duration::from_millis(100)));
        let window = cx.add_window(|_, _| Blank).into();
        owner.update(cx, |owner, cx| {
            let period = Duration::from_millis(50);
            owner.interval = Some(Interval::while_shown(period, window, cx, |o, _| {
                o.ticks += 1
            }));
        });
        wait(cx, 60);
        assert_eq!(owner.read_with(cx, |o, _| o.ticks), 1);
        cx.simulate_window_visibility_change(window, WindowVisibility::Hidden);
        wait(cx, 200);
        assert_eq!(owner.read_with(cx, |o, _| o.ticks), 1);
        cx.simulate_window_visibility_change(window, WindowVisibility::Visible);
        wait(cx, 60);
        assert_eq!(owner.read_with(cx, |o, _| o.ticks), 2);
    }
}
