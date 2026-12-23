//! Integer day offsets from `today`: no DST drift, no clock read.

use std::collections::HashSet;

use kira_wire::model::AdeSettings;

/// The day of an undated task.
pub const LATER: i64 = 9999;

/// Cap on a task's span; an older stored estimate can exceed the bound the API now enforces.
const MAX_SPAN_DAYS: i64 = 60;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Estimate {
    pub hours: f64,
    pub days: i64,
}

/// `30m`, `6h`, `2d`, `1w`; `None` for anything else.
pub fn parse_estimate(raw: &str, workday_hours: f64, span_day_share: f64) -> Option<Estimate> {
    let text = raw.trim().to_lowercase();
    let unit = text.chars().last()?;
    let number = text[..text.len() - unit.len_utf8()].trim_end();
    let mut parts = number.splitn(2, '.');
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if !parts.next().is_some_and(digits) || !parts.next().is_none_or(digits) {
        return None;
    }
    let n: f64 = number.parse().ok()?;
    let span = |days: f64| (days as i64).clamp(1, MAX_SPAN_DAYS);
    let spread = |days: i64| days as f64 * workday_hours * span_day_share;
    match unit {
        'm' => Some(Estimate {
            hours: n / 60.0,
            days: 1,
        }),
        'h' => Some(Estimate {
            hours: n,
            days: span((n / workday_hours - 1e-9).ceil()),
        }),
        'd' => {
            let days = span(n.ceil());
            let hours = if days == 1 {
                workday_hours
            } else {
                spread(days)
            };
            Some(Estimate { hours, days })
        }
        'w' => {
            let days = span((n * 5.0).ceil());
            Some(Estimate {
                hours: spread(days),
                days,
            })
        }
        _ => None,
    }
}

/// A proleptic-Gregorian date; `month` counts from 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Date {
    pub year: i64,
    pub month: u32,
    pub day: u32,
}

/// Days since 1970-01-01 (Hinnant's `days_from_civil`).
fn days_from_civil(date: Date) -> i64 {
    let month = i64::from(date.month);
    let year = date.year - i64::from(month <= 2);
    let era = year.div_euclid(400);
    let yoe = year - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + i64::from(date.day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The inverse of [`days_from_civil`].
fn civil_from_days(days: i64) -> Date {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = (if mp < 10 { mp + 3 } else { mp - 9 }) as u32;
    Date {
        year: yoe + era * 400 + i64::from(month <= 2),
        month,
        day,
    }
}

/// Days since epoch of an ISO `YYYY-MM-DD`; `0` for a text that is none.
pub fn iso_to_days(iso: &str) -> i64 {
    let mut parts = iso.split('-').map(str::parse::<i64>);
    match (parts.next(), parts.next(), parts.next()) {
        (Some(Ok(year)), Some(Ok(month @ 1..=12)), Some(Ok(day @ 1..=31))) => {
            days_from_civil(Date {
                year,
                month: month as u32,
                day: day as u32,
            })
        }
        _ => 0,
    }
}

/// The day `offset` days after `today`, as ISO.
pub fn offset_to_iso(today: &str, offset: i64) -> String {
    let date = civil_from_days(iso_to_days(today) + offset);
    format!("{}-{:02}-{:02}", date.year, date.month, date.day)
}

pub fn iso_to_offset(today: &str, iso: &str) -> i64 {
    iso_to_days(iso) - iso_to_days(today)
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Calendar {
    pub today_days: i64,
    pub off_days: HashSet<i64>,
    pub work_weekend: HashSet<i64>,
}

impl Calendar {
    pub fn new(today: &str, settings: &AdeSettings) -> Self {
        let today_days = iso_to_days(today);
        let offsets = |dates: &[String]| {
            dates
                .iter()
                .map(|d| iso_to_days(d) - today_days)
                .collect::<HashSet<_>>()
        };
        Self {
            today_days,
            off_days: offsets(&settings.off_days),
            work_weekend: offsets(&settings.work_weekend_days),
        }
    }

    pub fn date(&self, offset: i64) -> Date {
        civil_from_days(self.today_days + offset)
    }

    /// `0` is Sunday.
    pub fn weekday(&self, offset: i64) -> u32 {
        // Day 0 of the epoch was a Thursday.
        ((self.today_days + offset).rem_euclid(7) as u32 + 4) % 7
    }

    pub fn is_weekend(&self, offset: i64) -> bool {
        matches!(self.weekday(offset), 0 | 6)
    }

    pub fn is_day_off(&self, offset: i64) -> bool {
        self.off_days.contains(&offset)
    }

    fn is_off(&self, offset: i64) -> bool {
        self.is_day_off(offset) || (self.is_weekend(offset) && !self.work_weekend.contains(&offset))
    }

    pub fn next_work(&self, offset: i64) -> i64 {
        let mut next = offset + 1;
        while self.is_off(next) {
            next += 1;
        }
        next
    }

    pub fn first_work(&self, offset: i64) -> i64 {
        if self.is_off(offset) {
            self.next_work(offset)
        } else {
            offset
        }
    }

    /// `count` working days from `start`, `start` itself included whatever it is.
    pub fn span(&self, start: i64, count: i64) -> Vec<i64> {
        let mut days = vec![start];
        let mut day = start;
        while (days.len() as i64) < count {
            day = self.next_work(day);
            days.push(day);
        }
        days
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DayChange {
    WorkingDay,
    Weekend,
    WorkThisDay,
    DayOff,
}

/// What a day's context menu offers: the stored lists it rewrites.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DayMenu {
    pub change: DayChange,
    pub off_days: Option<Vec<String>>,
    pub work_weekend_days: Option<Vec<String>>,
    /// Tasks start on the day being taken off: offer to move them.
    pub confirm: bool,
}

/// `None` on Later and past days. A day off wins over a weekend, a weekend over a weekday.
pub fn day_menu(
    calendar: &Calendar,
    settings: &AdeSettings,
    today: &str,
    day: i64,
    starts: usize,
) -> Option<DayMenu> {
    if day == LATER || day < 0 {
        return None;
    }
    let iso = offset_to_iso(today, day);
    let without = |dates: &[String]| -> Vec<String> {
        dates.iter().filter(|d| **d != iso).cloned().collect()
    };
    let menu = |change, off_days, work_weekend_days| DayMenu {
        change,
        off_days,
        work_weekend_days,
        confirm: change == DayChange::DayOff && starts > 0,
    };
    Some(if calendar.is_day_off(day) {
        let off = without(&settings.off_days);
        menu(DayChange::WorkingDay, Some(off), None)
    } else if !calendar.is_weekend(day) {
        // Past dates are dropped as a new one is stored.
        let mut off: Vec<String> = without(&settings.off_days);
        off.retain(|d| d.as_str() >= today);
        off.push(iso.clone());
        menu(DayChange::DayOff, Some(off), None)
    } else if calendar.work_weekend.contains(&day) {
        let work = without(&settings.work_weekend_days);
        menu(DayChange::Weekend, None, Some(work))
    } else {
        let mut work = settings.work_weekend_days.clone();
        work.push(iso.clone());
        menu(DayChange::WorkThisDay, None, Some(work))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_round_trip_across_months_and_leap_days() {
        assert_eq!(iso_to_days("1970-01-01"), 0);
        assert_eq!(offset_to_iso("2028-02-28", 1), "2028-02-29");
        assert_eq!(offset_to_iso("2026-12-31", 1), "2027-01-01");
        assert_eq!(iso_to_offset("2026-09-22", "2026-10-01"), 9);
    }

    #[test]
    fn estimates_span_working_days() {
        let parse = |raw| parse_estimate(raw, 6.0, 0.5);
        assert_eq!(
            parse("30m"),
            Some(Estimate {
                hours: 0.5,
                days: 1
            })
        );
        assert_eq!(
            parse("7h"),
            Some(Estimate {
                hours: 7.0,
                days: 2
            })
        );
        assert_eq!(
            parse("1d"),
            Some(Estimate {
                hours: 6.0,
                days: 1
            })
        );
        assert_eq!(
            parse("1w"),
            Some(Estimate {
                hours: 15.0,
                days: 5
            })
        );
        assert_eq!(parse("1.d"), None);
        assert_eq!(parse("x"), None);
    }
}
