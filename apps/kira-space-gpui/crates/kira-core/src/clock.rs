//! Wall time, zone and locale: what the formats take. Time is a start value plus the executor's
//! monotonic time, so a test moves the clock. Nothing else reads the system's time.

use std::time::Instant;

use gpui::{App, Global};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use kira_i18n::format::{Locale, system_locale};

pub struct Clock {
    start: Timestamp,
    since: Instant,
    zone: TimeZone,
    locale: Locale,
}

impl Global for Clock {}

impl Clock {
    /// A clock that reads `start` now. A test host passes its own time, zone and locale.
    pub fn install(start: Timestamp, zone: TimeZone, locale: Locale, cx: &mut App) {
        let since = cx.background_executor().now();
        cx.set_global(Self {
            start,
            since,
            zone,
            locale,
        });
    }

    /// The app's clock: the system's time, zone and locale, read once.
    pub fn install_system(cx: &mut App) {
        Self::install(Timestamp::now(), TimeZone::system(), system_locale(), cx);
    }

    pub fn now(cx: &App) -> Timestamp {
        let clock = cx.global::<Self>();
        let elapsed = cx.background_executor().now().duration_since(clock.since);
        clock.start.checked_add(elapsed).unwrap_or(Timestamp::MAX)
    }

    pub fn zone(cx: &App) -> TimeZone {
        cx.global::<Self>().zone.clone()
    }

    pub fn locale(cx: &App) -> &Locale {
        &cx.global::<Self>().locale
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use gpui::TestAppContext;
    use jiff::Timestamp;
    use jiff::tz::TimeZone;
    use kira_i18n::format::system_locale;

    use super::Clock;

    #[gpui::test]
    fn follows_the_executors_time(cx: &mut TestAppContext) {
        let start = Timestamp::UNIX_EPOCH;
        cx.update(|cx| Clock::install(start, TimeZone::UTC, system_locale(), cx));
        cx.executor().advance_clock(Duration::from_secs(90));
        let now = cx.update(|cx| Clock::now(cx));
        assert_eq!(now.as_second(), 90);
    }
}
