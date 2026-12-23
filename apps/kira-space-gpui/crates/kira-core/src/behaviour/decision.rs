//! A prompt that waits for an answer and counts down. It keys on the request id: a queue that goes
//! from request A to B starts the countdown again, which a "has a request" flag never would.

use std::time::Duration;

use gpui::{App, Context};
use jiff::Timestamp;

use crate::clock::Clock;
use crate::timer::Interval;

const TICK: Duration = Duration::from_secs(1);

#[derive(Default)]
pub struct PendingDecision {
    id: Option<String>,
    expires: Option<Timestamp>,
    tick: Option<Interval>,
}

impl PendingDecision {
    /// Follows the request at the head of the queue. The view redraws every second while one waits.
    pub fn follow<V: 'static>(
        &mut self,
        id: Option<&str>,
        expires: Option<Timestamp>,
        cx: &mut Context<V>,
    ) {
        self.expires = expires;
        if self.id.as_deref() == id {
            return;
        }
        self.id = id.map(str::to_owned);
        self.tick = self
            .id
            .is_some()
            .then(|| Interval::new(TICK, cx, |_, cx| cx.notify()));
        cx.notify();
    }

    pub fn id(&self) -> Option<&str> {
        self.id.as_deref()
    }

    /// Whole seconds left, rounded up; 0 without an expiry.
    pub fn remaining_seconds(&self, cx: &App) -> u64 {
        let Some(expires) = self.expires else {
            return 0;
        };
        let left = expires.duration_since(Clock::now(cx)).as_millis().max(0);
        u64::try_from((left + 999) / 1000).unwrap_or(u64::MAX)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use gpui::{AppContext as _, TestAppContext};
    use jiff::Timestamp;
    use jiff::tz::TimeZone;
    use kira_i18n::format::system_locale;

    use super::PendingDecision;
    use crate::clock::Clock;

    #[gpui::test]
    fn counts_down_per_request(cx: &mut TestAppContext) {
        cx.update(|cx| Clock::install(Timestamp::UNIX_EPOCH, TimeZone::UTC, system_locale(), cx));
        let view = cx.new(|_| PendingDecision::default());
        let expires = Timestamp::from_second(30).ok();
        view.update(cx, |d, cx| d.follow(Some("a"), expires, cx));
        assert_eq!(cx.update(|cx| view.read(cx).remaining_seconds(cx)), 30);
        cx.executor().advance_clock(Duration::from_millis(1200));
        assert_eq!(cx.update(|cx| view.read(cx).remaining_seconds(cx)), 29);
        cx.executor().advance_clock(Duration::from_secs(40));
        assert_eq!(cx.update(|cx| view.read(cx).remaining_seconds(cx)), 0);
        view.update(cx, |d, cx| d.follow(None, None, cx));
        assert_eq!(view.read_with(cx, |d, _| d.id().map(str::to_owned)), None);
    }
}
