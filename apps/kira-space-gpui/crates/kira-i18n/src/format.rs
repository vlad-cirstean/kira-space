//! The web's number, date and list formats. Time and zone are arguments: this crate has no clock.
//! Text is in the system's locale, as in the browser.

use icu_datetime::DateTimeFormatter;
use icu_datetime::fieldsets::YMD;
use icu_datetime::input::Date;
use icu_decimal::DecimalFormatter;
use icu_decimal::input::Decimal;
use icu_list::ListFormatter;
use icu_list::options::ListFormatterOptions;
use jiff::Timestamp;
use jiff::tz::TimeZone;

pub use icu_locale_core::Locale;

/// The system's locale, or `en-US` when it names none.
pub fn system_locale() -> Locale {
    sys_locale::get_locale()
        .and_then(|name| name.parse().ok())
        .unwrap_or(icu_locale_core::locale!("en-US"))
}

/// A zone of the time zone database, `None` for an unknown name.
pub fn zone(name: &str) -> Option<TimeZone> {
    TimeZone::get(name).ok()
}

/// A count with the locale's digit grouping. `None` when the locale data is unusable.
pub fn count(locale: &Locale, n: i64) -> Option<String> {
    let formatter = DecimalFormatter::try_new(locale.into(), Default::default()).ok()?;
    Some(formatter.format(&Decimal::from(n)).to_string())
}

/// The medium date of `at` in `zone`.
pub fn medium_date(locale: &Locale, at: Timestamp, zone: &TimeZone) -> Option<String> {
    let date = at.to_zoned_datetime(zone.clone()).date();
    let input = Date::try_new_iso(
        i32::from(date.year()),
        u8::try_from(date.month()).ok()?,
        u8::try_from(date.day()).ok()?,
    )
    .ok()?;
    let formatter = DateTimeFormatter::try_new(locale.into(), YMD::medium()).ok()?;
    Some(formatter.format(&input).to_string())
}

/// `a, b and c` in the locale's words.
pub fn and_list(locale: &Locale, items: &[&str]) -> Option<String> {
    let formatter =
        ListFormatter::try_new_and(locale.into(), ListFormatterOptions::default()).ok()?;
    Some(formatter.format(items.iter()).to_string())
}
