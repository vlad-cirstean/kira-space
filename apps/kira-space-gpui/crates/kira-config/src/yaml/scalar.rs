//! What a YAML scalar's text means, by the rules the Go side reads it with (yaml.v3).

use std::sync::LazyLock;

use regex::Regex;

/// The type a plain scalar resolves to.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Resolved {
    Null,
    Bool(bool),
    /// Canonical decimal digits.
    Int(String),
    Float(f64),
    /// A date or time; its value stays the text.
    Timestamp,
    Merge,
    Str,
}

static FLOAT: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^[-+]?(\.[0-9]+|[0-9]+(\.[0-9]*)?)([eE][-+]?[0-9]+)?$").ok());

static TIMESTAMP: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r"^([0-9]{4})-([0-9]{1,2})-([0-9]{1,2})(?:(?:[Tt]([0-9]{1,2}):([0-9]{1,2}):([0-9]{1,2})(?:[.,][0-9]+)?(?:Z|[-+][0-9]{2}:[0-9]{2}))|(?: ([0-9]{1,2}):([0-9]{1,2}):([0-9]{1,2})(?:[.,][0-9]+)?))?$",
    )
    .ok()
});

fn float_shaped(text: &str) -> bool {
    FLOAT.as_ref().is_some_and(|p| p.is_match(text))
}

/// The type of an untagged plain scalar.
pub(crate) fn resolve(text: &str) -> Resolved {
    match text {
        "" | "~" | "null" | "Null" | "NULL" => return Resolved::Null,
        "true" | "True" | "TRUE" => return Resolved::Bool(true),
        "false" | "False" | "FALSE" => return Resolved::Bool(false),
        ".nan" | ".NaN" | ".NAN" => return Resolved::Float(f64::NAN),
        ".inf" | ".Inf" | ".INF" | "+.inf" | "+.Inf" | "+.INF" => {
            return Resolved::Float(f64::INFINITY);
        }
        "-.inf" | "-.Inf" | "-.INF" => return Resolved::Float(f64::NEG_INFINITY),
        "<<" => return Resolved::Merge,
        _ => {}
    }
    match text.as_bytes()[0] {
        b'.' => float_of(text).map_or(Resolved::Str, Resolved::Float),
        b'0'..=b'9' | b'+' | b'-' => number(text),
        _ => Resolved::Str,
    }
}

fn number(text: &str) -> Resolved {
    if is_timestamp(text) {
        return Resolved::Timestamp;
    }
    let plain = text.replace('_', "");
    if let Some(digits) = int_of(&plain) {
        return Resolved::Int(digits);
    }
    if float_shaped(&plain)
        && let Some(float) = float_of(&plain)
    {
        return Resolved::Float(float);
    }
    Resolved::Str
}

fn float_of(text: &str) -> Option<f64> {
    if !float_shaped(text) {
        return None;
    }
    text.parse::<f64>().ok().filter(|f| f.is_finite())
}

/// Go's `ParseInt`/`ParseUint` with base 0: `0x`, `0o`, `0b` and a leading `0` for octal.
fn int_of(text: &str) -> Option<String> {
    let (negative, rest) = match text.as_bytes().first()? {
        b'-' => (true, &text[1..]),
        b'+' => (false, &text[1..]),
        _ => (false, text),
    };
    let lower = rest.get(..2).map(str::to_ascii_lowercase);
    let (radix, digits) = match lower.as_deref() {
        Some("0x") => (16, &rest[2..]),
        Some("0o") => (8, &rest[2..]),
        Some("0b") => (2, &rest[2..]),
        _ if rest.len() > 1 && rest.starts_with('0') => (8, &rest[1..]),
        _ => (10, rest),
    };
    if digits.is_empty() || !digits.chars().all(|c| c.is_digit(radix)) {
        return None;
    }
    let value = u64::from_str_radix(digits, radix).ok()?;
    if !negative {
        return Some(value.to_string());
    }
    // An unsigned value has no sign, so a negative one must fit i64.
    if value > i64::MIN.unsigned_abs() {
        return None;
    }
    Some(if value == 0 {
        "0".to_owned()
    } else {
        format!("-{value}")
    })
}

fn is_timestamp(text: &str) -> bool {
    let Some(found) = TIMESTAMP.as_ref().and_then(|p| p.captures(text)) else {
        return false;
    };
    let at = |i: usize| found.get(i).map_or(0, |m| m.as_str().parse().unwrap_or(99));
    let (year, month, day): (u32, u32, u32) = (at(1), at(2), at(3));
    let (hour, minute, second) = if found.get(4).is_some() {
        (at(4), at(5), at(6))
    } else {
        (at(7), at(8), at(9))
    };
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return false,
    };
    (1..=days).contains(&day) && hour < 24 && minute < 60 && second < 60
}

/// Go's `strconv.FormatFloat(f, 'g', -1, 64)` for a finite number.
pub(crate) fn format_general(value: f64) -> String {
    format_float(value, -4, 6)
}

/// Go's `encoding/json` number format for a finite number.
pub(crate) fn format_json(value: f64) -> String {
    let magnitude = value.abs();
    if magnitude != 0.0 && !(1e-6..1e21).contains(&magnitude) {
        let text = format_float(value, 0, 0);
        return text.replace("e-0", "e-");
    }
    format!("{value}")
}

/// `%e` when the decimal exponent is below `low` or at least `high`, else `%f`, both shortest.
fn format_float(value: f64, low: i32, high: i32) -> String {
    let scientific = format!("{value:e}");
    let (mantissa, exponent) = scientific.split_once('e').unwrap_or((&scientific, "0"));
    let exponent: i32 = exponent.parse().unwrap_or(0);
    if exponent < low || exponent >= high {
        let sign = if exponent < 0 { '-' } else { '+' };
        return format!("{mantissa}e{sign}{:02}", exponent.unsigned_abs());
    }
    format!("{value}")
}
