//! The date picker's arithmetic: an instant as wall-clock fields in a zone, and a month's grid.

use jiff::civil;
use jiff::tz::TimeZone;

use super::Zone;
use super::timestamp::{datetime, from_fields, zone_of};

/// Wall-clock fields; `month` is 1..=12.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DateParts {
    pub year: i32,
    pub month: i32,
    pub day: i32,
    pub hour: i32,
    pub minute: i32,
    pub second: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DayCell {
    pub year: i32,
    pub month: i32,
    pub day: i32,
    pub in_month: bool,
}

pub fn date_parts(ms: i64, zone: Zone, local: &TimeZone) -> Option<DateParts> {
    let at = datetime(ms, &zone_of(zone, local))?;
    Some(DateParts {
        year: at.year().into(),
        month: at.month().into(),
        day: at.day().into(),
        hour: at.hour().into(),
        minute: at.minute().into(),
        second: at.second().into(),
    })
}

/// The instant of `parts` in `zone`; a day past the month's end rolls over.
pub fn instant_of(parts: DateParts, zone: Zone, local: &TimeZone) -> Option<i64> {
    from_fields(
        [
            parts.year.into(),
            parts.month.into(),
            parts.day.into(),
            parts.hour.into(),
            parts.minute.into(),
            parts.second.into(),
        ],
        0,
        zone,
        local,
    )
}

/// Six weeks from the Monday on or before the first of `month`, so the grid never changes height.
pub fn day_cells(year: i32, month: i32) -> Vec<DayCell> {
    let first = i16::try_from(year)
        .ok()
        .zip(i8::try_from(month).ok())
        .and_then(|(y, m)| civil::Date::new(y, m, 1).ok());
    let Some(first) = first else {
        return Vec::new();
    };
    let lead = i64::from(first.weekday().to_monday_zero_offset());
    let day = jiff::SignedDuration::from_hours(24);
    let Ok(mut at) = first.checked_sub(day * i32::try_from(lead).unwrap_or(0)) else {
        return Vec::new();
    };
    let mut cells = Vec::with_capacity(42);
    for _ in 0..42 {
        cells.push(DayCell {
            year: at.year().into(),
            month: at.month().into(),
            day: at.day().into(),
            in_month: i32::from(at.month()) == month,
        });
        let Ok(next) = at.tomorrow() else { break };
        at = next;
    }
    cells
}
