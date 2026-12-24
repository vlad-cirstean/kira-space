//! Timestamp parsing and re-encoding in the spelling a value already used. An instant is epoch
//! milliseconds.

use std::sync::LazyLock;

use jiff::Timestamp;
use jiff::civil;
use jiff::tz::TimeZone;
use regex::Regex;

use super::CellFormat;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShapeKind {
    EpochSeconds,
    EpochMillis,
    Iso8601,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Offset {
    None,
    Z,
    Hours,
    Colon,
    Compact,
}

/// The spelling a value used, so re-encoding keeps its byte shape.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shape {
    pub kind: ShapeKind,
    separator: char,
    offset: Offset,
    offset_minutes: i64,
    /// The original sub-second digits, which may be finer than milliseconds.
    pub fraction: String,
    date_only: bool,
}

impl Shape {
    /// A plain shape for a value with no spelling to keep.
    pub fn plain(kind: ShapeKind) -> Self {
        Self {
            kind,
            separator: 'T',
            offset: if kind == ShapeKind::Iso8601 {
                Offset::Z
            } else {
                Offset::None
            },
            offset_minutes: 0,
            fraction: String::new(),
            date_only: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zone {
    Local,
    Utc,
}

static ISO_PARTS: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r"^([0-9]{4})-([0-9]{2})-([0-9]{2})(?:([T ])([0-9]{2}):([0-9]{2})(?::([0-9]{2})(?:\.([0-9]{1,9}))?)?(Z|[+-][0-9]{2}(?::?[0-9]{2})?)?)?$",
    )
    .ok()
});
static EDITABLE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r"^([0-9]{4})-([0-9]{2})-([0-9]{2})[ T]([0-9]{2}):([0-9]{2})(?::([0-9]{2})(?:\.([0-9]{1,9}))?)?$",
    )
    .ok()
});
static EPOCH: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^-?[0-9]+(?:\.([0-9]+))?$").ok());

const MS_PER_DAY: i64 = 86_400_000;
/// The range a browser date holds.
const MAX_MS: f64 = 8.64e15;

/// The milliseconds of a fraction's digits, rounded.
fn fraction_ms(digits: &str) -> i64 {
    format!("0.{digits}")
        .parse::<f64>()
        .map_or(0, |f| (f * 1000.0).round() as i64)
}

/// Civil fields as if in UTC. A day past the month's end rolls over, as `Date.UTC` does.
fn civil_ms(year: i64, month: i64, day: i64, time: [i64; 3], ms: i64) -> Option<i64> {
    let first = civil::Date::new(i16::try_from(year).ok()?, i8::try_from(month).ok()?, 1).ok()?;
    let days = TimeZone::UTC
        .to_timestamp(first.to_datetime(civil::Time::midnight()))
        .ok()?
        .as_millisecond();
    let [hour, minute, second] = time;
    Some(days + (day - 1) * MS_PER_DAY + ((hour * 60 + minute) * 60 + second) * 1000 + ms)
}

pub(super) fn datetime(ms: i64, zone: &TimeZone) -> Option<civil::DateTime> {
    Some(zone.to_datetime(Timestamp::from_millisecond(ms).ok()?))
}

fn iso_parts(text: &str) -> Option<(i64, Shape)> {
    let parts = ISO_PARTS.as_ref()?.captures(text)?;
    let number = |at: usize| parts.get(at).and_then(|m| m.as_str().parse::<i64>().ok());
    let (year, month, day) = (number(1)?, number(2)?, number(3)?);
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let date_only = parts.get(4).is_none();
    let time = [
        number(5).unwrap_or(0),
        number(6).unwrap_or(0),
        number(7).unwrap_or(0),
    ];
    // 60 tolerates a leap second.
    if time[0] > 23 || time[1] > 59 || time[2] > 60 {
        return None;
    }
    let raw = parts.get(9).map_or("", |m| m.as_str());
    let (offset, offset_minutes) = match raw {
        "" => (Offset::None, 0),
        "Z" => (Offset::Z, 0),
        _ => {
            let sign = if raw.starts_with('-') { -1 } else { 1 };
            let rest = &raw[1..];
            let style = match rest.len() {
                2 => Offset::Hours,
                4 => Offset::Compact,
                _ => Offset::Colon,
            };
            let hours: i64 = rest.get(..2)?.parse().ok()?;
            let minutes: i64 = if rest.len() > 2 {
                rest.get(rest.len() - 2..)?.parse().ok()?
            } else {
                0
            };
            (style, sign * (hours * 60 + minutes))
        }
    };
    let fraction = parts.get(8).map_or("", |m| m.as_str()).to_owned();
    let ms = civil_ms(year, month, day, time, fraction_ms(&fraction))? - offset_minutes * 60_000;
    Some((
        ms,
        Shape {
            kind: ShapeKind::Iso8601,
            separator: if parts.get(4).map(|m| m.as_str()) == Some(" ") {
                ' '
            } else {
                'T'
            },
            offset,
            offset_minutes,
            fraction,
            date_only,
        },
    ))
}

/// The instant a timestamp-shaped value names, with the shape it was spelled in.
pub fn parse_timestamp(format: CellFormat, text: &str) -> Option<(i64, Shape)> {
    let value = text.trim();
    let (kind, scale) = match format {
        CellFormat::EpochSeconds => (ShapeKind::EpochSeconds, 1000.0),
        CellFormat::EpochMillis => (ShapeKind::EpochMillis, 1.0),
        CellFormat::Iso8601 => return iso_parts(value),
        _ => return None,
    };
    // Only a plain signed decimal: a blank cell is not 1970.
    let parts = EPOCH.as_ref()?.captures(value)?;
    let ms = value.parse::<f64>().ok()? * scale;
    if !ms.is_finite() || ms.abs() > MAX_MS {
        return None;
    }
    let mut shape = Shape::plain(kind);
    if kind == ShapeKind::EpochSeconds {
        shape.fraction = parts.get(1).map_or("", |m| m.as_str()).to_owned();
    }
    Some((ms.trunc() as i64, shape))
}

/// The original digits while the millisecond value is unchanged, else the new ones at the same
/// width.
fn fraction_of(shape: &Shape, ms: i64) -> String {
    if ms == fraction_ms(&shape.fraction) {
        return shape.fraction.clone();
    }
    let width = shape.fraction.len();
    let mut digits = format!("{ms:03}");
    while digits.len() < width {
        digits.push('0');
    }
    digits.truncate(width);
    digits
}

/// The inverse of `parse_timestamp`; `None` past the calendar's range.
pub fn encode_timestamp(shape: &Shape, ms: i64) -> Option<String> {
    match shape.kind {
        ShapeKind::EpochMillis => Some(ms.to_string()),
        ShapeKind::EpochSeconds if shape.fraction.is_empty() => {
            Some((ms + 500).div_euclid(1000).to_string())
        }
        ShapeKind::EpochSeconds => {
            let sign = if ms < 0 { "-" } else { "" };
            let abs = ms.unsigned_abs();
            let fraction = fraction_of(shape, i64::try_from(abs % 1000).ok()?);
            Some(format!("{sign}{}.{fraction}", abs / 1000))
        }
        ShapeKind::Iso8601 => {
            let at = datetime(ms + shape.offset_minutes * 60_000, &TimeZone::UTC)?;
            let date = format!("{:04}-{:02}-{:02}", at.year(), at.month(), at.day());
            if shape.date_only {
                return Some(date);
            }
            let mut text = format!(
                "{date}{}{:02}:{:02}:{:02}",
                shape.separator,
                at.hour(),
                at.minute(),
                at.second()
            );
            if !shape.fraction.is_empty() {
                text.push('.');
                text.push_str(&fraction_of(shape, i64::from(at.millisecond())));
            }
            let sign = if shape.offset_minutes < 0 { '-' } else { '+' };
            let abs = shape.offset_minutes.abs();
            let (hours, minutes) = (abs / 60, abs % 60);
            match shape.offset {
                Offset::None => {}
                Offset::Z => text.push('Z'),
                Offset::Hours => text.push_str(&format!("{sign}{hours:02}")),
                Offset::Compact => text.push_str(&format!("{sign}{hours:02}{minutes:02}")),
                Offset::Colon => text.push_str(&format!("{sign}{hours:02}:{minutes:02}")),
            }
            Some(text)
        }
    }
}

/// `2024-01-15T10:23:45.123Z`, as the web's `toISOString`.
pub(super) fn iso_utc(ms: i64) -> String {
    let mut shape = Shape::plain(ShapeKind::Iso8601);
    shape.fraction = "000".to_owned();
    encode_timestamp(&shape, ms).unwrap_or_default()
}

const MONTHS: [&str; 12] = [
    "JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC",
];

fn reading(at: civil::DateTime, zone: &str) -> String {
    let month = MONTHS[usize::from(at.month().unsigned_abs()).saturating_sub(1) % 12];
    format!(
        "{month} {:02} {}, {:02}:{:02}:{:02} {zone}",
        at.day(),
        at.year(),
        at.hour(),
        at.minute(),
        at.second()
    )
}

pub fn utc_text(ms: i64) -> Option<String> {
    Some(reading(datetime(ms, &TimeZone::UTC)?, "UTC"))
}

pub fn local_text(ms: i64, zone: &TimeZone) -> Option<String> {
    let at = Timestamp::from_millisecond(ms).ok()?;
    let info = zone.to_offset_info(at);
    Some(reading(zone.to_datetime(at), info.abbreviation()))
}

pub(super) fn zone_of(zone: Zone, local: &TimeZone) -> TimeZone {
    match zone {
        Zone::Local => local.clone(),
        Zone::Utc => TimeZone::UTC,
    }
}

/// `YYYY-MM-DD HH:mm:ss[.fff]`, the translate pane's field text.
pub fn to_editable(
    ms: i64,
    zone: Zone,
    local: &TimeZone,
    fraction_digits: usize,
) -> Option<String> {
    let at = datetime(ms, &zone_of(zone, local))?;
    let mut text = format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
        at.year(),
        at.month(),
        at.day(),
        at.hour(),
        at.minute(),
        at.second()
    );
    if fraction_digits > 0 {
        let mut digits = format!("{:03}", at.millisecond());
        while digits.len() < fraction_digits {
            digits.push('0');
        }
        digits.truncate(fraction_digits);
        text.push('.');
        text.push_str(&digits);
    }
    Some(text)
}

/// The inverse of `to_editable`; `None` unless a complete in-range datetime.
pub fn from_editable(text: &str, zone: Zone, local: &TimeZone) -> Option<i64> {
    let parts = EDITABLE.as_ref()?.captures(text.trim())?;
    let number = |at: usize| parts.get(at).and_then(|m| m.as_str().parse::<i64>().ok());
    let (year, month, day) = (number(1)?, number(2)?, number(3)?);
    let time = [number(4)?, number(5)?, number(6).unwrap_or(0)];
    if !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || time[0] > 23
        || time[1] > 59
        || time[2] > 60
    {
        return None;
    }
    let ms = parts.get(7).map_or(0, |m| fraction_ms(m.as_str()));
    from_fields(
        [year, month, day, time[0], time[1], time[2]],
        ms,
        zone,
        local,
    )
}

/// The instant of wall-clock fields `[year, month, day, hour, minute, second]` in `zone`.
pub(super) fn from_fields(fields: [i64; 6], ms: i64, zone: Zone, local: &TimeZone) -> Option<i64> {
    let [year, month, day, hour, minute, second] = fields;
    let wall = civil_ms(year, month, day, [hour, minute, second], ms)?;
    let at = datetime(wall, &TimeZone::UTC)?;
    Some(zone_of(zone, local).to_timestamp(at).ok()?.as_millisecond())
}

#[cfg(test)]
mod tests {
    use super::CellFormat::{EpochMillis, EpochSeconds, Iso8601};
    use super::*;

    fn round_trip(format: CellFormat, text: &str) -> Option<String> {
        let (ms, shape) = parse_timestamp(format, text)?;
        encode_timestamp(&shape, ms)
    }

    #[test]
    fn re_encoding_keeps_the_spelling() {
        for text in [
            "0001-01-01",
            "0901-03-15",
            "0050-06-15T10:20:30Z",
            "0099-12-31",
            "2024-05-01T10:20:30.123Z",
            "2024-01-15 10:23:45.901743+00",
            "2024-01-15T10:23:45-0530",
        ] {
            assert_eq!(round_trip(Iso8601, text).as_deref(), Some(text));
        }
        for text in [
            "1700000000",
            "1700000000.5",
            "1700000000.123456",
            "-1700000000.5",
        ] {
            assert_eq!(round_trip(EpochSeconds, text).as_deref(), Some(text));
        }
    }

    #[test]
    fn only_a_plain_decimal_is_an_epoch() {
        for text in ["0x10", "1e9", "", "   "] {
            assert_eq!(parse_timestamp(EpochSeconds, text), None);
        }
        assert_eq!(parse_timestamp(EpochMillis, "0x10"), None);
        assert_eq!(
            parse_timestamp(EpochSeconds, "-100").map(|p| p.0),
            Some(-100_000)
        );
    }

    #[test]
    fn an_edited_instant_re_emits_at_the_original_width() {
        let (ms, shape) = parse_timestamp(EpochSeconds, "1700000000.5")
            .unwrap_or_else(|| (0, Shape::plain(ShapeKind::EpochSeconds)));
        assert_eq!(
            encode_timestamp(&shape, ms + 250).as_deref(),
            Some("1700000000.7")
        );
        let whole = Shape::plain(ShapeKind::EpochSeconds);
        assert_eq!(
            encode_timestamp(&whole, 1_700_000_000_600).as_deref(),
            Some("1700000001")
        );
    }

    #[test]
    fn editable_text_is_read_in_its_zone() {
        let utc = TimeZone::UTC;
        let ms = from_editable("0001-01-01 00:00:00", Zone::Utc, &utc);
        assert_eq!(
            ms.and_then(|ms| to_editable(ms, Zone::Utc, &utc, 0))
                .as_deref(),
            Some("0001-01-01 00:00:00")
        );
        assert_eq!(from_editable("2024-13-01 00:00", Zone::Utc, &utc), None);
    }
}
