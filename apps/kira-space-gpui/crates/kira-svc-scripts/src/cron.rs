//! The cron grammar of a schedule and its next instants in a zone.
//!
//! The grammar is the Go app's (`gronx`), which takes forms `croner` refuses, such as a step past
//! the field's range. So each field is read here into the values it names, and `croner` only
//! searches for the next instant of those.

use std::collections::BTreeSet;

use croner::Cron;
use croner::parser::CronParser;
use jiff::tz::{Offset, TimeZone};
use jiff::{SignedDuration, Timestamp, ZonedDateTime};
use kira_messages::messages::catalog::backend as catalog;

use crate::model::ScriptError;

pub const MAX_NEXT: usize = 10;

const CRON_AT: &str = "/schedule/cron";
const ZONE_AT: &str = "/schedule/timezone";

const BOUNDS: [(u32, u32); 5] = [(0, 59), (0, 23), (1, 31), (1, 12), (0, 7)];
const DAY: usize = 2;
const WEEKDAY: usize = 4;

const NAMES: [(&str, &str); 19] = [
    ("SUN", "0"),
    ("MON", "1"),
    ("TUE", "2"),
    ("WED", "3"),
    ("THU", "4"),
    ("FRI", "5"),
    ("SAT", "6"),
    ("JAN", "1"),
    ("FEB", "2"),
    ("MAR", "3"),
    ("APR", "4"),
    ("MAY", "5"),
    ("JUN", "6"),
    ("JUL", "7"),
    ("AUG", "8"),
    ("SEP", "9"),
    ("OCT", "10"),
    ("NOV", "11"),
    ("DEC", "12"),
];

fn invalid() -> ScriptError {
    ScriptError::new(CRON_AT, catalog::CORE_RUNS_CRON_INVALID_BODY)
}

/// Checks a 5-field expression: no `@` names, seconds or years.
pub fn check(expr: &str) -> Result<(), ScriptError> {
    parse(expr).map(drop)
}

/// Checks an IANA zone by its exact name; empty is UTC and `Local` is the system's.
pub fn check_zone(name: &str) -> Result<(), ScriptError> {
    zone(name, &TimeZone::UTC).map(drop)
}

/// The zone a name stands for, as [`next`] reads it: empty is UTC, `Local` is `local`.
pub fn zone(name: &str, local: &TimeZone) -> Result<TimeZone, ScriptError> {
    let found = match name {
        "" | "UTC" => Some(TimeZone::UTC),
        "Local" => Some(local.clone()),
        // `jiff` finds a name in any case, the Go app only as it is spelled.
        name => TimeZone::get(name)
            .ok()
            .filter(|tz| tz.iana_name() == Some(name)),
    };
    found.ok_or_else(|| ScriptError::new(ZONE_AT, catalog::CORE_RUNS_TIMEZONE_UNKNOWN_BODY))
}

/// The next `count` instants after `after` in the zone, at most [`MAX_NEXT`]. A local time that
/// does not exist is skipped, and one that comes twice fires once. `Local` is the zone of `after`,
/// which a clock gives in the system's.
pub fn next(
    expr: &str,
    zone_name: &str,
    after: &ZonedDateTime,
    count: usize,
) -> Result<Vec<ZonedDateTime>, ScriptError> {
    let (cron, every_minute) = parse(expr)?;
    let tz = zone(zone_name, after.time_zone())?;
    let after = after.timestamp();
    let count = count.min(MAX_NEXT);
    let mut out = Vec::with_capacity(count);
    // `croner` searches the wall clock, which has no gaps; the zone is applied afterwards. As the
    // Go app does, a search for every minute can still turn back into a repeated hour, and any
    // other goes on from the wall time of `after`.
    let offset = if every_minute {
        [-1, 0, 1]
            .into_iter()
            .filter_map(|days| {
                after
                    .checked_add(SignedDuration::from_hours(days * 24))
                    .ok()
            })
            .map(|at| tz.to_offset(at))
            .min()
            .unwrap_or(Offset::UTC)
    } else {
        tz.to_offset(after)
    };
    let mut wall = offset
        .to_datetime(after)
        .to_zoned_datetime(TimeZone::UTC)
        .map_err(|_| invalid())?;
    while out.len() < count {
        wall = cron
            .find_next_occurrence(&wall, false)
            .map_err(|_| invalid())?;
        let at = instant(&tz, wall.timestamp())?.to_zoned_datetime(tz.clone());
        if at.timestamp() > after && at.datetime() == wall.datetime() {
            out.push(at);
        }
    }
    Ok(out)
}

/// The instant a wall time stands for, given as if it were UTC. This is the choice the Go app's
/// `time.Date` makes for a time that comes twice: the later one east of UTC, the earlier one west.
fn instant(tz: &TimeZone, wall: Timestamp) -> Result<Timestamp, ScriptError> {
    let back = |offset: Offset| {
        wall.checked_sub(SignedDuration::from_secs(i64::from(offset.seconds())))
            .map_err(|_| invalid())
    };
    let guess = back(tz.to_offset(wall))?;
    back(tz.to_offset(guess))
}

/// The search for an expression, and whether it names every minute.
fn parse(expr: &str) -> Result<(Cron, bool), ScriptError> {
    let expr = expr.trim();
    if expr.split_whitespace().count() != 5 || expr.starts_with('@') {
        return Err(ScriptError::new(
            CRON_AT,
            catalog::CORE_RUNS_CRON_FIELDS_BODY,
        ));
    }
    let fields = normalize(expr);
    let [minute, hour, day, month, weekday] = fields.as_slice() else {
        return Err(invalid());
    };
    let mut out = Vec::with_capacity(5);
    for (pos, field) in [minute, hour, day, month, weekday].into_iter().enumerate() {
        out.push(field_values(pos, field).ok_or_else(invalid)?);
    }
    // Both day fields must match when the day of month starts with `*`, or the weekday with
    // `*/`; else either one does.
    let both = weekday.starts_with("*/") || day.starts_with('*') || day == "?";
    let cron = CronParser::builder()
        .dom_and_dow(both)
        .build()
        .parse(&out.join(" "))
        .map_err(|_| invalid())?;
    let every_minute = out
        .first()
        .is_some_and(|minute| minute == "*" || minute.split(',').count() == 60);
    Ok((cron, every_minute))
}

/// Upper case, single spaces, and each month or day name as its number, wherever it stands.
fn normalize(expr: &str) -> Vec<String> {
    let upper = expr.to_uppercase();
    let mut text = String::with_capacity(upper.len());
    let mut rest = upper.as_str();
    while let Some(c) = rest.chars().next() {
        if let Some((name, number)) = NAMES.iter().find(|(name, _)| rest.starts_with(name)) {
            text.push_str(number);
            rest = &rest[name.len()..];
        } else {
            text.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    text.split_ascii_whitespace().map(str::to_owned).collect()
}

/// One field as `croner` takes it: `*`, or every value it names and its `L`, `W` and `#` items.
fn field_values(pos: usize, field: &str) -> Option<String> {
    if field == "*" || field == "?" {
        return Some("*".to_owned());
    }
    if !field.split(',').all(|item| well_formed(pos, item)) {
        return None;
    }
    let mut values = BTreeSet::new();
    let mut marked = Vec::new();
    for item in field.split(',') {
        if item == "*" || item == "?" {
            // The Go app stops reading the list here.
            let (low, high) = BOUNDS[pos];
            values.extend(low..=if pos == WEEKDAY { 6 } else { high });
            break;
        }
        if (pos == DAY || pos == WEEKDAY) && item.contains(['L', 'W', '#']) {
            marked.push(marked_item(pos, item)?);
        } else {
            values.extend(item_values(pos, item)?);
        }
    }
    let list: Vec<String> = values.iter().map(u32::to_string).chain(marked).collect();
    (!list.is_empty()).then(|| list.join(","))
}

fn digits(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit())
}

fn well_formed(pos: usize, item: &str) -> bool {
    if item.is_empty() {
        return false;
    }
    if item.contains(['L', 'W', '#']) {
        let suffixed = |mark: char| item.strip_suffix(mark).is_some_and(digits);
        let shaped = match pos {
            DAY => item == "L" || suffixed('W'),
            WEEKDAY => {
                suffixed('L')
                    || item
                        .split_once('#')
                        .is_some_and(|(day, nth)| digits(day) && digits(nth))
            }
            _ => false,
        };
        if !shaped {
            return false;
        }
    }
    item.split_once('/')
        .is_none_or(|(_, step)| !step.is_empty() && !step.contains('/'))
}

fn number(text: &str) -> Option<i64> {
    text.parse().ok()
}

fn bounded(pos: usize, text: &str) -> Option<u32> {
    let (low, high) = BOUNDS[pos];
    u32::try_from(number(text)?)
        .ok()
        .filter(|v| (low..=high).contains(v))
}

/// The values a plain item, a range or a step names.
fn item_values(pos: usize, item: &str) -> Option<Vec<u32>> {
    let (low, high) = BOUNDS[pos];
    let weekday = pos == WEEKDAY;
    // Sunday is 0; a 7 is read as the Go app reads it in each form.
    let last = if weekday { 6 } else { high };
    let all = low..=last;
    if let Some((range, step)) = item.split_once('/') {
        let step = u32::try_from(number(step)?).ok().filter(|&s| s > 0)?;
        if item.starts_with("*/") {
            return Some(all.filter(|v| (v - low).is_multiple_of(step)).collect());
        }
        let (start, end) = match range.split_once('-') {
            Some((start, end)) => (bounded(pos, start)?, Some(bounded(pos, end)?)),
            None => (bounded(pos, range)?, None),
        };
        if end.is_some_and(|end| end < start) {
            return None;
        }
        let start = if weekday && start == 7 && end != Some(7) {
            0
        } else {
            start
        };
        let end = end.unwrap_or(high);
        let on = |v: u32| v >= start && v <= end && (v - start).is_multiple_of(step);
        return Some(
            all.filter(|&v| on(v) || (weekday && v == 0 && on(7)))
                .collect(),
        );
    }
    if let Some((start, end)) = item.split_once('-') {
        let (mut start, end) = (bounded(pos, start)?, bounded(pos, end)?);
        if weekday && start == 7 && end != 7 {
            start = 0;
        }
        if end < start {
            return None;
        }
        let within = |v: u32| (start..=end).contains(&v);
        return Some(
            all.filter(|&v| within(v) || (weekday && v == 0 && end == 7))
                .collect(),
        );
    }
    let value = bounded(pos, item)?;
    Some(vec![if weekday { value % 7 } else { value }])
}

/// `L`, `15W`, `5L` or `1#2`, checked and written plainly.
fn marked_item(pos: usize, item: &str) -> Option<String> {
    if pos == DAY {
        if item == "L" {
            return Some(item.to_owned());
        }
        let day = bounded(DAY, item.strip_suffix('W')?)?;
        return Some(format!("{day}W"));
    }
    if let Some(day) = item.strip_suffix('L') {
        return Some(format!("{}L", bounded(WEEKDAY, day)? % 7));
    }
    let item = item.replace("7#", "0#");
    let (day, nth) = item.split_once('#')?;
    let day = bounded(WEEKDAY, day)?;
    let nth = number(nth).filter(|n| (1..=5).contains(n))?;
    Some(format!("{}#{nth}", day % 7))
}
