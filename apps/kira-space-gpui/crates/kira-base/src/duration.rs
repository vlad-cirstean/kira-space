//! Durations as the Go app's files write them.

use jiff::SignedDuration;

const LIMIT: u64 = 1 << 63;

fn unit_nanos(unit: &str) -> Option<u64> {
    Some(match unit {
        "ns" => 1,
        // The micro sign and the Greek mu both.
        "us" | "\u{b5}s" | "\u{3bc}s" => 1_000,
        "ms" => 1_000_000,
        "s" => 1_000_000_000,
        "m" => 60_000_000_000,
        "h" => 3_600_000_000_000,
        _ => return None,
    })
}

fn digits(text: &str) -> (&str, &str) {
    let end = text
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(text.len());
    text.split_at(end)
}

/// The digits after the point, as a numerator and its scale; digits past `i64` are dropped.
fn fraction(digits: &str) -> (u64, f64) {
    let (mut value, mut scale) = (0u64, 1f64);
    for byte in digits.bytes() {
        let next = value
            .checked_mul(10)
            .and_then(|v| v.checked_add(u64::from(byte - b'0')));
        match next {
            Some(next) if next <= LIMIT => value = next,
            _ => break,
        }
        scale *= 10.0;
    }
    (value, scale)
}

/// What Go's `time.ParseDuration` takes, and nothing else: `1h30m`, `1.5h`, `.5h`, `0`.
pub fn go_duration(text: &str) -> Option<SignedDuration> {
    let negative = text.starts_with('-');
    let mut rest = text.strip_prefix(['-', '+']).unwrap_or(text);
    if rest == "0" {
        return Some(SignedDuration::ZERO);
    }
    if rest.is_empty() {
        return None;
    }
    let mut total = 0u64;
    while !rest.is_empty() {
        let (whole, after) = digits(rest);
        let (part, after) = after.strip_prefix('.').map_or(("", after), digits);
        if whole.is_empty() && part.is_empty() {
            return None;
        }
        let end = after
            .find(|c: char| c == '.' || c.is_ascii_digit())
            .unwrap_or(after.len());
        let (unit, after) = after.split_at(end);
        let unit = unit_nanos(unit)?;
        let mut value = if whole.is_empty() {
            0
        } else {
            whole.parse::<u64>().ok()?.checked_mul(unit)?
        };
        let (numerator, scale) = fraction(part);
        if numerator > 0 {
            // Go's own float step, so that the last nanosecond rounds as there.
            value = value.checked_add((numerator as f64 * (unit as f64 / scale)) as u64)?;
        }
        total = total.checked_add(value).filter(|&t| t <= LIMIT)?;
        rest = after;
    }
    let nanos = if negative {
        0i64.checked_sub_unsigned(total)?
    } else {
        i64::try_from(total).ok()?
    };
    Some(SignedDuration::from_nanos(nanos))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Answers of Go 1.27 for the same texts.
    #[test]
    fn takes_what_go_takes() {
        for (text, want) in [
            ("0", Some(0)),
            ("-0", Some(0)),
            ("", None),
            ("-", None),
            ("1h30m", Some(5_400_000_000_000)),
            ("1.5h", Some(5_400_000_000_000)),
            (".5h", Some(1_800_000_000_000)),
            ("1.h", Some(3_600_000_000_000)),
            (".h", None),
            ("-1.5h", Some(-5_400_000_000_000)),
            ("+3s", Some(3_000_000_000)),
            ("3m2m", Some(300_000_000_000)),
            ("1us", Some(1_000)),
            ("1\u{b5}s", Some(1_000)),
            ("1\u{3bc}s", Some(1_000)),
            ("1 h", None),
            ("1h ", None),
            ("1hour", None),
            ("PT1H", None),
            ("1", None),
            ("h", None),
            ("1d", None),
            ("1..5h", None),
            ("0.0000000000001ns", Some(0)),
            ("0.100000000000000000000h", Some(360_000_000_000)),
            ("9223372036854775807ns", Some(i64::MAX)),
            ("9223372036854775808ns", None),
            ("-9223372036854775808ns", Some(i64::MIN)),
            ("2562047h47m16.854775808s", None),
            ("99999999999999999999s", None),
        ] {
            let got = go_duration(text).map(|d| i64::try_from(d.as_nanos()).unwrap());
            assert_eq!(got, want, "{text:?}");
        }
    }
}
