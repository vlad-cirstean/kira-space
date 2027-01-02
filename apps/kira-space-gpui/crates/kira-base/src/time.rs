//! Stored time text: what JavaScript's `toISOString()` writes, as Go's `internal/kiratime`. "Now"
//! comes from a [`Clock`](crate::clock::Clock), never from here.

use jiff::Timestamp;

/// `2006-01-02T15:04:05.000Z`, in UTC.
pub fn iso(at: Timestamp) -> String {
    at.strftime("%Y-%m-%dT%H:%M:%S%.3fZ").to_string()
}

/// Reads [`iso`] text, or RFC 3339 with any fraction: not every producer trims to three digits.
pub fn parse_iso(text: &str) -> Result<Timestamp, jiff::Error> {
    text.parse()
}

pub fn iso_to_ms(text: &str) -> Result<i64, jiff::Error> {
    parse_iso(text).map(Timestamp::as_millisecond)
}

/// The stored form of an instant; empty when `ms` is outside the calendar.
pub fn ms_to_iso(ms: i64) -> String {
    Timestamp::from_millisecond(ms).map_or_else(|_| String::new(), iso)
}

/// For text this code always writes: a malformed one reads as 0.
pub fn iso_or_zero(text: &str) -> i64 {
    iso_to_ms(text).unwrap_or(0)
}

/// `20060102T150405Z`, in UTC: the stamp in a backup's name.
pub fn stamp(at: Timestamp) -> String {
    at.strftime("%Y%m%dT%H%M%SZ").to_string()
}
