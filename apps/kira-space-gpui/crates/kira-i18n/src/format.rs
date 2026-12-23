//! The web's number, date and list formats. Time and zone are arguments: this crate has no clock.
//! Words are English, dates and numbers follow the locale, as in the browser.

use icu_datetime::fieldsets::{E, M, MDE, YMD};
use icu_datetime::input::{Date, DateTime, Time};
use icu_datetime::preferences::HourCycle;
use icu_datetime::{DateTimeFormatter, DateTimeFormatterPreferences};
use icu_decimal::DecimalFormatter;
use icu_decimal::input::Decimal;
use icu_list::ListFormatter;
use icu_list::options::ListFormatterOptions;
use jiff::Timestamp;
use jiff::civil;
use jiff::tz::TimeZone;

pub use icu_locale_core::Locale;

use crate::Translator;
use crate::messages::catalog::format as words;

const MINUTE_MS: f64 = 60_000.0;
const HOUR_MS: f64 = 60.0 * MINUTE_MS;
const DAY_MS: f64 = 24.0 * HOUR_MS;
const MONTH_MS: f64 = 30.0 * DAY_MS;
const YEAR_MS: f64 = 365.0 * DAY_MS;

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

/// The system's zone name, `UTC` when it has none.
pub fn local_timezone() -> String {
    TimeZone::system()
        .iana_name()
        .map_or_else(|| "UTC".to_owned(), str::to_owned)
}

// JavaScript number rounding.

/// `Math.round`: halves go up.
fn js_round(x: f64) -> f64 {
    let floor = x.floor();
    if x - floor >= 0.5 { floor + 1.0 } else { floor }
}

/// Rounds the decimal text `digits` (no sign, `.` optional) to `places`, halves away from zero.
fn round_text(digits: &str, places: usize) -> String {
    let (whole, fraction) = digits.split_once('.').unwrap_or((digits, ""));
    let mut kept: Vec<u8> = whole.bytes().map(|b| b - b'0').collect();
    let whole_len = kept.len();
    let mut fraction: Vec<u8> = fraction.bytes().map(|b| b - b'0').collect();
    let round_up = fraction.get(places).is_some_and(|d| *d >= 5);
    fraction.resize(places, 0);
    kept.extend(&fraction);
    if round_up {
        let mut index = kept.len();
        loop {
            if index == 0 {
                kept.insert(0, 1);
                break;
            }
            index -= 1;
            if kept[index] == 9 {
                kept[index] = 0;
            } else {
                kept[index] += 1;
                break;
            }
        }
    }
    let whole_len = whole_len + (kept.len() - whole_len - places);
    let text: String = kept.iter().map(|d| char::from(b'0' + d)).collect();
    if places == 0 {
        text
    } else {
        format!("{}.{}", &text[..whole_len], &text[whole_len..])
    }
}

/// `Number.prototype.toFixed`: the exact value of the double, halves away from zero.
pub fn to_fixed(x: f64, places: usize) -> String {
    let negative = x.is_sign_negative() && x != 0.0;
    let exact = format!("{:.*}", places + 30, x.abs());
    let text = round_text(&exact, places);
    let zero = text.bytes().all(|b| b == b'0' || b == b'.');
    if negative && !zero {
        format!("-{text}")
    } else {
        text
    }
}

/// The text `Intl.NumberFormat` rounds: the shortest text of the double, halves away from zero.
fn rounded(x: f64, places: usize) -> String {
    let shortest = format!("{}", x.abs());
    let text = round_text(&shortest, places);
    if x.is_sign_negative() {
        format!("-{text}")
    } else {
        text
    }
}

fn decimal_text(locale: &Locale, text: &str) -> String {
    let Ok(value) = Decimal::try_from_str(text) else {
        return text.to_owned();
    };
    match DecimalFormatter::try_new(locale.into(), Default::default()) {
        Ok(formatter) => formatter.format(&value).to_string(),
        Err(_) => text.to_owned(),
    }
}

/// A count with the locale's digit grouping.
pub fn count(locale: &Locale, n: i64) -> String {
    decimal_text(locale, &n.to_string())
}

/// A count that may have up to three decimals, as `Intl.NumberFormat` writes it.
pub fn count_float(locale: &Locale, n: f64) -> String {
    let text = rounded(n, 3);
    let text = if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    };
    decimal_text(locale, &text)
}

/// A score or multiplier with two decimals: `0.82`, `1.10`.
pub fn score(locale: &Locale, n: f64) -> String {
    decimal_text(locale, &rounded(n, 2))
}

const BYTE_UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];

/// 1024 steps, one decimal under 100, none above.
pub fn bytes(bytes: f64) -> String {
    let mut value = bytes.max(0.0);
    let mut unit = 0;
    while unit < BYTE_UNITS.len() - 1 && js_round(value) >= 1024.0 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        return format!("{} B", js_round(value));
    }
    let text = to_fixed(value, if value < 99.95 { 1 } else { 0 });
    if text == "1024" && unit < BYTE_UNITS.len() - 1 {
        return format!("1.0 {}", BYTE_UNITS[unit + 1]);
    }
    format!("{text} {}", BYTE_UNITS[unit])
}

/// Multi-core CPU can pass 100%.
pub fn percent(n: f64) -> String {
    if n >= 100.0 {
        format!("{}%", js_round(n))
    } else {
        format!("{}%", to_fixed(n, 1))
    }
}

pub fn duration(tr: &Translator, ms: f64) -> String {
    if ms < 1.0 {
        return tr.t(words::DURATION_MS, &[("value", to_fixed(ms, 2).into())]);
    }
    if ms < 1000.0 {
        return tr.t(words::DURATION_MS, &[("value", whole(js_round(ms)).into())]);
    }
    let tenths = js_round(ms / 100.0) / 10.0;
    if tenths < 60.0 {
        return tr.t(
            words::DURATION_SECONDS_COMPACT,
            &[("seconds", to_fixed(tenths, 1).into())],
        );
    }
    let total_seconds = js_round(ms / 1000.0) as i64;
    let minutes = total_seconds / 60;
    if minutes < 60 {
        return tr.t(
            words::DURATION_MINUTES_SECONDS,
            &[
                ("minutes", minutes.into()),
                ("seconds", (total_seconds % 60).into()),
            ],
        );
    }
    tr.t(
        words::DURATION_HOURS_MINUTES,
        &[
            ("hours", (minutes / 60).into()),
            ("minutes", (minutes % 60).into()),
        ],
    )
}

fn whole(x: f64) -> i64 {
    x as i64
}

/// `ceil` rounds a partial second up, so a countdown never shows 0s early.
pub fn compact_duration(tr: &Translator, ms: f64, ceil: bool) -> String {
    let seconds = whole(
        if ceil {
            (ms / 1000.0).ceil()
        } else {
            (ms / 1000.0).floor()
        }
        .max(0.0),
    );
    if seconds < 60 {
        return tr.t(
            words::DURATION_SECONDS_COMPACT,
            &[("seconds", seconds.into())],
        );
    }
    let minutes = seconds / 60;
    let rest = seconds % 60;
    if minutes < 60 {
        return if rest == 0 {
            tr.t(words::RELATIVE_UNIT_MINUTE, &[("count", minutes.into())])
        } else {
            tr.t(
                words::DURATION_MINUTES_SECONDS,
                &[("minutes", minutes.into()), ("seconds", rest.into())],
            )
        };
    }
    let hours = minutes / 60;
    if hours >= 24 {
        let rest_hours = hours % 24;
        let days = hours / 24;
        return if rest_hours == 0 {
            tr.t(words::RELATIVE_UNIT_DAY, &[("count", days.into())])
        } else {
            tr.t(
                words::DURATION_DAYS_HOURS,
                &[("days", days.into()), ("hours", rest_hours.into())],
            )
        };
    }
    let rest_minutes = minutes % 60;
    if rest_minutes == 0 {
        tr.t(words::RELATIVE_UNIT_HOUR, &[("count", hours.into())])
    } else {
        tr.t(
            words::DURATION_HOURS_MINUTES,
            &[("hours", hours.into()), ("minutes", rest_minutes.into())],
        )
    }
}

/// An amount in US dollars: `$0.42`, `0,42 $`. Only the symbol's place is language data here:
/// `de` and the languages that follow its pattern put it after the amount.
pub fn currency(locale: &Locale, usd: f64) -> String {
    let number = decimal_text(locale, &rounded(usd.abs(), 2));
    let sign = if usd < 0.0 && number.bytes().any(|b| b.is_ascii_digit() && b != b'0') {
        "-"
    } else {
        ""
    };
    match locale.id.language.as_str() {
        "de" | "fr" | "es" | "it" | "nl" | "pl" | "ru" | "sv" | "da" | "nb" | "fi" | "cs"
        | "tr" | "pt" | "uk" | "hu" | "ro" | "sk" | "bg" | "el" => format!("{sign}{number}\u{a0}$"),
        _ => format!("{sign}${number}"),
    }
}

/// A running clock: `m:ss`, or `h:mm:ss` from the first hour.
pub fn elapsed(ms: f64) -> String {
    let total = whole((ms / 1000.0).floor().max(0.0));
    let seconds = total % 60;
    let minutes = total / 60;
    if minutes < 60 {
        format!("{minutes}:{seconds:02}")
    } else {
        format!("{}:{:02}:{seconds:02}", minutes / 60, minutes % 60)
    }
}

/// `5m ago`, `in 5m`; a future instant reads `in …`.
pub fn relative(tr: &Translator, at_ms: i64, now_ms: i64) -> String {
    let diff = (now_ms - at_ms) as f64;
    let abs = diff.abs();
    if abs < MINUTE_MS {
        return tr.t(words::RELATIVE_JUST_NOW, &[]);
    }
    let (unit, count_message) = if abs < HOUR_MS {
        (MINUTE_MS, words::RELATIVE_UNIT_MINUTE)
    } else if abs < DAY_MS {
        (HOUR_MS, words::RELATIVE_UNIT_HOUR)
    } else if abs < MONTH_MS {
        (DAY_MS, words::RELATIVE_UNIT_DAY)
    } else if abs < YEAR_MS {
        (MONTH_MS, words::AGE_MONTHS)
    } else {
        (YEAR_MS, words::AGE_YEARS)
    };
    let time = tr.t(
        count_message,
        &[("count", whole((abs / unit).floor()).into())],
    );
    let wrap = if diff > 0.0 {
        words::RELATIVE_PAST
    } else {
        words::RELATIVE_FUTURE
    };
    tr.t(wrap, &[("time", time.into())])
}

/// A past timestamp in seconds as `5m`, `3mo`; a future one (clock skew) clamps to `<1m`.
pub fn age_compact(tr: &Translator, timestamp_seconds: i64, now_ms: i64) -> String {
    let delta = ((now_ms as f64 / 1000.0).floor() as i64 - timestamp_seconds).max(0);
    const MINUTE: i64 = 60;
    const HOUR: i64 = 60 * MINUTE;
    const DAY: i64 = 24 * HOUR;
    const MONTH: i64 = 30 * DAY;
    const YEAR: i64 = 365 * DAY;
    let (message, n) = if delta < MINUTE {
        return tr.t(words::AGE_NOW, &[]);
    } else if delta < HOUR {
        (words::RELATIVE_UNIT_MINUTE, delta / MINUTE)
    } else if delta < DAY {
        (words::RELATIVE_UNIT_HOUR, delta / HOUR)
    } else if delta < MONTH {
        (words::RELATIVE_UNIT_DAY, delta / DAY)
    } else if delta < YEAR {
        (words::AGE_MONTHS, delta / MONTH)
    } else {
        (words::AGE_YEARS, delta / YEAR)
    };
    tr.t(message, &[("count", n.into())])
}

fn civil_of(at_ms: i64, zone: &TimeZone) -> Option<civil::DateTime> {
    Some(zone.to_datetime(Timestamp::from_millisecond(at_ms).ok()?))
}

// Macros, because the calendar type of `Date` is not nameable without a dependency on its crate.
macro_rules! icu_date {
    ($at:expr) => {
        Date::try_new_iso(
            i32::from($at.year()),
            u8::try_from($at.month()).ok()?,
            u8::try_from($at.day()).ok()?,
        )
        .ok()?
    };
}

macro_rules! icu_date_time {
    ($at:expr) => {
        DateTime {
            date: icu_date!($at),
            time: Time::try_new(
                u8::try_from($at.hour()).ok()?,
                u8::try_from($at.minute()).ok()?,
                u8::try_from($at.second()).ok()?,
                0,
            )
            .ok()?,
        }
    };
}

fn prefs(locale: &Locale) -> DateTimeFormatterPreferences {
    locale.into()
}

/// `Oct 11, 2026, 4:29 AM`: medium date, short time, in `zone`.
pub fn date_time(locale: &Locale, at_ms: i64, zone: &TimeZone) -> Option<String> {
    let at = civil_of(at_ms, zone)?;
    let input = icu_date_time!(at);
    let formatter = DateTimeFormatter::try_new(prefs(locale), YMD::medium().with_time_hm()).ok()?;
    Some(formatter.format(&input).to_string())
}

/// `Sun, Oct 11` in `zone`.
pub fn weekday_date(locale: &Locale, at_ms: i64, zone: &TimeZone) -> Option<String> {
    let at = civil_of(at_ms, zone)?;
    let input = icu_date!(at);
    let formatter = DateTimeFormatter::try_new(prefs(locale), MDE::medium()).ok()?;
    Some(formatter.format(&input).to_string())
}

/// `2024-03-14 09:41` in UTC; always 16 characters.
pub fn absolute_utc(timestamp_seconds: i64) -> String {
    let at = Timestamp::from_second(timestamp_seconds)
        .map(|t| TimeZone::UTC.to_datetime(t))
        .unwrap_or_default();
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}",
        at.year(),
        at.month(),
        at.day(),
        at.hour(),
        at.minute()
    )
}

/// `Sun 04:29`, 24-hour, in `zone`; an unknown zone name reads as UTC.
pub fn zoned_weekday_clock(locale: &Locale, at_ms: i64, zone_name: &str) -> Option<String> {
    let zone = zone(zone_name).unwrap_or(TimeZone::UTC);
    let at = civil_of(at_ms, &zone)?;
    let input = icu_date_time!(at);
    let mut preferences = prefs(locale);
    preferences.hour_cycle = Some(HourCycle::H23);
    let formatter = DateTimeFormatter::try_new(preferences, E::short().with_time_hm()).ok()?;
    Some(formatter.format(&input).to_string())
}

/// Weekday or month name length.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NameStyle {
    Long,
    Short,
}

/// Weekday names, Sunday first.
pub fn weekday_names(locale: &Locale, style: NameStyle) -> Option<Vec<String>> {
    let fieldset = match style {
        NameStyle::Long => E::long(),
        NameStyle::Short => E::short(),
    };
    let formatter = DateTimeFormatter::try_new(prefs(locale), fieldset).ok()?;
    (1..=7)
        .map(|day| {
            Some(
                formatter
                    .format(&Date::try_new_iso(2023, 1, day).ok()?)
                    .to_string(),
            )
        })
        .collect()
}

/// Month names, January first.
pub fn month_names(locale: &Locale, style: NameStyle) -> Option<Vec<String>> {
    let fieldset = match style {
        NameStyle::Long => M::long(),
        NameStyle::Short => M::medium(),
    };
    let formatter = DateTimeFormatter::try_new(prefs(locale), fieldset).ok()?;
    (1..=12)
        .map(|month| {
            Some(
                formatter
                    .format(&Date::try_new_iso(2023, month, 1).ok()?)
                    .to_string(),
            )
        })
        .collect()
}

/// `04:29:57.123` in `zone`.
pub fn clock_time(at_ms: i64, zone: &TimeZone) -> Option<String> {
    let at = civil_of(at_ms, zone)?;
    Some(format!(
        "{:02}:{:02}:{:02}.{:03}",
        at.hour(),
        at.minute(),
        at.second(),
        at.subsec_nanosecond() / 1_000_000
    ))
}

/// An em dash, never an empty cell or `-`.
pub fn display_value(value: Option<&str>) -> String {
    match value {
        None | Some("") => "—".to_owned(),
        Some(text) => text.to_owned(),
    }
}

/// `a, b and c` in the locale's words.
pub fn join_list(locale: &Locale, items: &[&str]) -> String {
    ListFormatter::try_new_and(locale.into(), ListFormatterOptions::default())
        .map_or_else(|_| items.join(", "), |f| f.format(items.iter()).to_string())
}

/// Sentences with one space between; the separator is locale data in the web, English here.
pub fn join_sentences(parts: &[&str]) -> String {
    parts
        .iter()
        .copied()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}
