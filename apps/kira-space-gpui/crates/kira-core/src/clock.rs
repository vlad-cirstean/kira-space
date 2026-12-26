//! Wall time, zone and locale: what the formats take. Time is a start value plus the executor's
//! monotonic time, so a test moves the clock. Nothing else reads the system's time.

use std::time::{Duration, Instant};

use gpui::{App, Global, Task};
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp};
use kira_i18n::format::{Locale, system_locale};

/// Wall time may differ from the clock by this much before the clock follows it.
const DRIFT: SignedDuration = SignedDuration::from_secs(1);
/// How often the app's clock compares itself with wall time.
const DRIFT_CHECK: Duration = Duration::from_secs(30);

pub struct Clock {
    start: Timestamp,
    since: Instant,
    zone: TimeZone,
    locale: Locale,
    /// Follows the system's wall time. A fixed clock (a test host's) never moves on its own.
    follows_wall: bool,
}

impl Global for Clock {}

impl Clock {
    /// A fixed clock that reads `start` now. A test host passes its own time, zone and locale.
    pub fn install(start: Timestamp, zone: TimeZone, locale: Locale, cx: &mut App) {
        Self::set(start, zone, locale, false, cx);
    }

    /// A fixed UTC clock reading `second` since the epoch, in the system locale.
    #[cfg(test)]
    pub(crate) fn install_fixed(second: i64, cx: &mut App) {
        let start = Timestamp::from_second(second).unwrap();
        Self::install(start, TimeZone::UTC, system_locale(), cx);
    }

    /// The app's clock: the system's time, zone and locale, read once. Sleep or a changed system
    /// time moves it back to wall time: see [`Clock::watch_drift`] and [`Clock::check_drift`].
    pub fn install_system(cx: &mut App) {
        Self::set(
            Timestamp::now(),
            TimeZone::system(),
            system_locale(),
            true,
            cx,
        );
    }

    fn set(start: Timestamp, zone: TimeZone, locale: Locale, follows_wall: bool, cx: &mut App) {
        let since = cx.background_executor().now();
        crate::text::install(locale.clone(), cx);
        cx.set_global(Self {
            start,
            since,
            zone,
            locale,
            follows_wall,
        });
    }

    pub fn now(cx: &App) -> Timestamp {
        let clock = cx.global::<Self>();
        let elapsed = cx.background_executor().now().duration_since(clock.since);
        clock.start.checked_add(elapsed).unwrap_or(Timestamp::MAX)
    }

    pub fn zone(cx: &App) -> TimeZone {
        cx.global::<Self>().zone.clone()
    }

    pub fn zone_name(cx: &App) -> String {
        Self::zone(cx).iana_name().unwrap_or("UTC").to_owned()
    }

    pub fn locale(cx: &App) -> &Locale {
        &cx.global::<Self>().locale
    }

    /// The ISO date (`2026-01-31`) of an epoch time in the app's zone; now when out of range.
    pub fn iso_date(ms: i64, cx: &App) -> String {
        let at = Timestamp::from_millisecond(ms).unwrap_or_else(|_| Self::now(cx));
        Self::zone(cx).to_datetime(at).date().to_string()
    }

    /// [`Clock::iso_date`] of now.
    pub fn today(cx: &App) -> String {
        Self::iso_date(Self::now(cx).as_millisecond(), cx)
    }

    /// An RFC 3339 instant as a date and time in the app's zone and locale.
    pub fn date_time(value: &str, cx: &App) -> Option<String> {
        let at = value.parse::<Timestamp>().ok()?;
        kira_i18n::format::date_time(Self::locale(cx), at.as_millisecond(), &Self::zone(cx))
    }

    /// Compares the clock with the system's wall time. Call on window focus.
    pub fn check_drift(cx: &mut App) -> bool {
        if !cx.global::<Self>().follows_wall {
            return false;
        }
        Self::follow(Timestamp::now(), cx)
    }

    /// Checks on a timer for as long as the task lives. The app holds it.
    pub fn watch_drift(cx: &App) -> Task<()> {
        cx.spawn(async move |cx| {
            loop {
                cx.background_executor().timer(DRIFT_CHECK).await;
                cx.update(Self::check_drift);
            }
        })
    }

    /// Anchors the clock to `wall` when it is over [`DRIFT`] away.
    pub(crate) fn follow(wall: Timestamp, cx: &mut App) -> bool {
        let off = wall.duration_since(Self::now(cx)).abs();
        if off <= DRIFT {
            return false;
        }
        let since = cx.background_executor().now();
        let clock = cx.global_mut::<Self>();
        clock.start = wall;
        clock.since = since;
        true
    }
}

/// Every IANA zone the clock knows, `UTC` first.
pub fn time_zones() -> Vec<String> {
    let mut out = vec!["UTC".to_owned()];
    out.extend(
        jiff::tz::db()
            .available()
            .map(|name| name.as_str().to_owned())
            .filter(|name| name != "UTC"),
    );
    out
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

    fn system_like(cx: &mut TestAppContext) {
        cx.update(|cx| {
            Clock::set(
                Timestamp::UNIX_EPOCH,
                TimeZone::UTC,
                system_locale(),
                true,
                cx,
            );
        });
    }

    #[gpui::test]
    fn follows_wall_time_after_a_jump(cx: &mut TestAppContext) {
        system_like(cx);
        cx.executor().advance_clock(Duration::from_secs(10));
        // The machine slept for an hour: wall time ran ahead of the executor's.
        let wall = Timestamp::from_second(3_600).unwrap();
        assert!(cx.update(|cx| Clock::follow(wall, cx)));
        assert_eq!(cx.update(|cx| Clock::now(cx)).as_second(), 3_600);
        cx.executor().advance_clock(Duration::from_secs(5));
        assert_eq!(cx.update(|cx| Clock::now(cx)).as_second(), 3_605);
    }

    #[gpui::test]
    fn ignores_a_small_difference(cx: &mut TestAppContext) {
        system_like(cx);
        cx.executor().advance_clock(Duration::from_secs(10));
        let wall = Timestamp::new(10, 800_000_000).unwrap();
        assert!(!cx.update(|cx| Clock::follow(wall, cx)));
        assert_eq!(cx.update(|cx| Clock::now(cx)).as_second(), 10);
    }

    #[gpui::test]
    fn a_fixed_clock_never_follows(cx: &mut TestAppContext) {
        cx.update(|cx| Clock::install_fixed(0, cx));
        cx.executor().advance_clock(Duration::from_secs(10));
        assert!(!cx.update(Clock::check_drift));
        assert_eq!(cx.update(|cx| Clock::now(cx)).as_second(), 10);
    }
}
