//! "5m ago" that stays current: the text is re-read from the app's clock exactly when it changes.

use std::time::Duration;

use gpui::{Context, IntoElement, ParentElement as _, Render, Subscription, Window, div};
use kira_i18n::{Translator, format};
use kira_ui::mark::{mark, text};
use kira_ui::timer::Debounce;

use crate::clock::Clock;

const MINUTE: i64 = 60_000;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;
const MONTH: i64 = 30 * DAY;
const YEAR: i64 = 365 * DAY;

/// Milliseconds until the text for an instant `diff` away (positive: in the past) changes.
pub fn next_change(diff: i64) -> u64 {
    let abs = diff.abs();
    let unit = match abs {
        a if a < MINUTE => return (MINUTE - a).unsigned_abs(),
        a if a < HOUR => MINUTE,
        a if a < DAY => HOUR,
        a if a < MONTH => DAY,
        a if a < YEAR => MONTH,
        _ => YEAR,
    };
    // A past instant ages toward the next multiple of its unit; a future one counts down to the
    // multiple below it.
    let wait = if diff > 0 {
        unit - abs % unit
    } else {
        abs % unit + 1
    };
    wait.unsigned_abs()
}

fn now_ms(cx: &gpui::App) -> i64 {
    Clock::now(cx).as_millisecond()
}

pub struct RelativeTime {
    at_ms: i64,
    translator: Translator,
    timer: Debounce<Self>,
    _clock: Subscription,
}

impl RelativeTime {
    pub fn new(at_ms: i64, cx: &mut Context<Self>) -> Self {
        let mut relative = Self {
            at_ms,
            translator: Translator::new(Clock::locale(cx).clone()),
            timer: Debounce::new(Duration::ZERO),
            // A clock moved to wall time after sleep leaves the running timer waiting too long.
            _clock: cx.observe_global::<Clock>(|relative, cx| {
                relative.schedule(cx);
                cx.notify();
            }),
        };
        relative.schedule(cx);
        relative
    }

    pub fn set(&mut self, at_ms: i64, cx: &mut Context<Self>) {
        self.at_ms = at_ms;
        self.schedule(cx);
        cx.notify();
    }

    pub fn text(&self, cx: &gpui::App) -> String {
        format::relative(&self.translator, self.at_ms, now_ms(cx))
    }

    fn schedule(&mut self, cx: &mut Context<Self>) {
        let wait = next_change(now_ms(cx) - self.at_ms);
        self.timer
            .call_after(Duration::from_millis(wait), cx, |relative, cx| {
                relative.schedule(cx);
                cx.notify();
            });
    }
}

impl Render for RelativeTime {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        mark("relative-time", div().child(text(self.text(cx))))
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use gpui::{AppContext as _, TestAppContext};

    use super::*;

    #[test]
    fn the_wait_ends_where_the_text_changes_for_past_and_future_instants() {
        assert_eq!(next_change(0), 60_000);
        assert_eq!(next_change(59_999), 1);
        assert_eq!(next_change(60_000), 60_000);
        assert_eq!(next_change(90 * MINUTE), (HOUR - 30 * MINUTE) as u64);
        // In 1h30m: "in 1h" until under an hour away.
        assert_eq!(next_change(-(HOUR + 30 * MINUTE)), (30 * MINUTE + 1) as u64);
        assert_eq!(next_change(-2 * MINUTE), 1);
    }

    #[gpui::test]
    fn the_text_follows_the_clock(cx: &mut TestAppContext) {
        cx.update(|cx| Clock::install_fixed(1_000_000, cx));
        let at = 1_000_000_000;
        let relative = cx.new(|cx| RelativeTime::new(at, cx));
        let read = |cx: &mut TestAppContext| relative.read_with(cx, |r, cx| r.text(cx));
        assert_eq!(read(cx), "just now");
        cx.executor().advance_clock(Duration::from_secs(60));
        cx.run_until_parked();
        assert_eq!(read(cx), "1m ago");
        cx.executor().advance_clock(Duration::from_secs(2 * 3600));
        cx.run_until_parked();
        assert_eq!(read(cx), "2h ago");

        // A sleep: the clock jumps, and the view is told at once.
        let told = Rc::new(Cell::new(false));
        let seen = told.clone();
        let _subscription = cx.update(|cx| cx.observe(&relative, move |_, _| seen.set(true)));
        let wall = jiff::Timestamp::from_second(1_000_000 + 4 * 24 * 3600).unwrap();
        cx.update(|cx| Clock::follow(wall, cx));
        cx.run_until_parked();
        assert!(told.get());
    }
}
