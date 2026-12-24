//! Catalog texts the ADE picks by data: a wait kind, a day.

use gpui::App;
use kira_ade_state::board::calendar::{Calendar, LATER};
use kira_core::clock::Clock;
use kira_core::text::t;
use kira_i18n::Arg;
use kira_i18n::format::{NameStyle, month_names, weekday_names};
use kira_i18n::messages::catalog::{ALL, common, space};

/// The message a state's `label_key` names.
pub(crate) fn keyed(key: &str, cx: &App) -> String {
    keyed_with(key, &[], cx)
}

pub(crate) fn keyed_with(key: &str, args: &[(&str, Arg)], cx: &App) -> String {
    ALL.iter()
        .find(|m| m.key() == key)
        .map_or_else(|| key.to_string(), |m| t(cx, *m, args))
}

pub(crate) fn month_name(month: u32, cx: &App) -> String {
    month_names(Clock::locale(cx), NameStyle::Short)
        .and_then(|names| names.get(month.saturating_sub(1) as usize).cloned())
        .unwrap_or_default()
}

/// `Today`, `Later`, else weekday and date.
pub(crate) fn day_label(calendar: &Calendar, offset: i64, cx: &App) -> String {
    match offset {
        LATER => t(cx, common::LATER_LABEL, &[]),
        0 => t(cx, space::COMMON_DAY_TODAY_LABEL, &[]),
        _ => {
            let weekday = weekday_names(Clock::locale(cx), NameStyle::Short)
                .and_then(|names| names.get(calendar.weekday(offset) as usize).cloned())
                .unwrap_or_default();
            format!("{weekday} {}", calendar.date(offset).day)
        }
    }
}

pub(crate) fn count(n: usize) -> Arg {
    Arg::Count(i64::try_from(n).unwrap_or(i64::MAX))
}
