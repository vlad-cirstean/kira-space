//! Every patched leaf against its bounds, in the order and words of the Go app.

use std::ops::RangeInclusive;

use kira_wire::model;

use crate::chord::valid_capture_hotkey;
use crate::numbers::go_float;

pub(crate) const OP_LOG_RETENTION_DAYS: RangeInclusive<i64> = 1..=365;
pub(crate) const EXPENSIVE_QUERY_ROWS: RangeInclusive<i64> = 1_000..=1_000_000_000;
pub(crate) const FETCH_AUTO_INTERVAL_MINUTES: RangeInclusive<i64> = 0..=1440;
// 0 follows the app, so the floor is 0.
pub(crate) const GRAPH_FONT_SIZE: RangeInclusive<i64> = 0..=24;
pub(crate) const HISTORY_DAYS: RangeInclusive<i64> = 1..=365;
pub(crate) const WORKDAY_HOURS: RangeInclusive<f64> = 1.0..=24.0;
pub(crate) const SPAN_DAY_SHARE: RangeInclusive<f64> = 0.05..=1.0;
pub(crate) const MOBILE_PORT: RangeInclusive<i64> = 1024..=65535;
pub(crate) const L2_BUDGET_MB: RangeInclusive<i64> = 8..=1024;
pub(crate) const REQUEST_TIMEOUT_MS: RangeInclusive<i64> = 0..=3_600_000;
pub(crate) const MAX_RESPONSE_MB: RangeInclusive<i64> = 0..=2048;
pub(crate) const MAX_REDIRECTS: RangeInclusive<i64> = 0..=100;
pub(crate) const KEPT_RETENTION_MINUTES: RangeInclusive<i64> = 5..=240;
const MAX_DATES: usize = 1000;

pub(crate) fn row_density(v: &str) -> bool {
    matches!(v, "compact" | "comfortable")
}

pub(crate) fn log_level(v: &str) -> bool {
    matches!(v, "off" | "error" | "warn" | "info" | "debug")
}

pub(crate) fn date_format(v: &str) -> bool {
    matches!(v, "relative" | "absolute")
}

pub(crate) fn setting_sources(v: &str) -> bool {
    matches!(v, "user" | "all")
}

pub(crate) fn http_version(v: &str) -> bool {
    matches!(v, "1.1" | "2")
}

pub(crate) fn exec_unknown(v: &str) -> bool {
    matches!(v, "allow" | "ask" | "deny")
}

pub(crate) fn page_size(v: i64) -> bool {
    matches!(v, 10 | 100 | 1000 | 10000)
}

/// `^[a-z][a-z0-9-]{0,31}$`.
pub(crate) fn provider_id(v: &str) -> bool {
    let bytes = v.as_bytes();
    bytes.len() <= 32
        && bytes.first().is_some_and(u8::is_ascii_lowercase)
        && bytes
            .iter()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-')
}

/// At most 1000 `YYYY-MM-DD` dates.
pub(crate) fn date_list(dates: &[String]) -> bool {
    dates.len() <= MAX_DATES
        && dates.iter().all(|date| {
            date.len() == 10
                && date.bytes().enumerate().all(|(at, b)| match at {
                    4 | 7 => b == b'-',
                    _ => b.is_ascii_digit(),
                })
        })
}

fn value<'a, T>(
    patched: Option<&'a T>,
    valid: impl FnOnce(&'a T) -> bool,
    refused: impl FnOnce(&'a T) -> String,
) -> Result<(), String> {
    match patched {
        Some(v) if !valid(v) => Err(refused(v)),
        _ => Ok(()),
    }
}

fn invalid(name: &str, patched: Option<&String>, valid: fn(&str) -> bool) -> Result<(), String> {
    value(
        patched,
        |v| valid(v),
        |v| format!("{name}: invalid value {v:?}"),
    )
}

fn number(name: &str, patched: Option<i64>, range: &RangeInclusive<i64>) -> Result<(), String> {
    value(
        patched.as_ref(),
        |v| range.contains(v),
        |v| format!("{name}: out of range value {v}"),
    )
}

fn float(name: &str, patched: Option<f64>, range: &RangeInclusive<f64>) -> Result<(), String> {
    value(
        patched.as_ref(),
        |v| range.contains(v),
        |v| format!("{name}: out of range value {}", go_float(*v)),
    )
}

/// Every section before `dbMcp`, and `dbMcp`'s leaves before its exec rules, which the Go program
/// judges. The error is the text after `repos: `.
pub(crate) fn before_exec(patch: &model::SettingsPatch) -> Result<(), String> {
    if let Some(a) = &patch.appearance {
        invalid(
            "appsettings: appearance.rowDensity",
            a.row_density.as_ref(),
            row_density,
        )?;
        invalid(
            "model: appearance.dateFormat",
            a.date_format.as_ref(),
            date_format,
        )?;
    }
    if let Some(a) = &patch.advanced {
        invalid(
            "model: advanced.gitLogLevel",
            a.git_log_level.as_ref(),
            log_level,
        )?;
        number(
            "model: advanced.opLogRetentionDays",
            a.op_log_retention_days,
            &OP_LOG_RETENTION_DAYS,
        )?;
        number(
            "model: advanced.expensiveQueryRows",
            a.expensive_query_rows,
            &EXPENSIVE_QUERY_ROWS,
        )?;
    }
    if let Some(g) = &patch.git {
        number(
            "model: git.fetchAutoIntervalMinutes",
            g.fetch_auto_interval_minutes,
            &FETCH_AUTO_INTERVAL_MINUTES,
        )?;
        number(
            "model: git.graphFontSize",
            g.graph_font_size,
            &GRAPH_FONT_SIZE,
        )?;
    }
    if let Some(a) = &patch.ade {
        ade(a)?;
    }
    if let Some(m) = &patch.mobile {
        number("model: mobile.port", m.port, &MOBILE_PORT)?;
    }
    if let Some(hotkey) = patch.capture.as_ref().and_then(|c| c.hotkey.as_ref())
        && !valid_capture_hotkey(hotkey)
    {
        return Err(format!(
            "model: capture.hotkey: invalid or reserved chord {hotkey:?}"
        ));
    }
    sections_of_data(patch)
}

fn ade(a: &model::AdePatch) -> Result<(), String> {
    number("model: ade.historyDays", a.history_days, &HISTORY_DAYS)?;
    for (name, dates) in [
        ("model: ade.offDays", &a.off_days),
        ("model: ade.workWeekendDays", &a.work_weekend_days),
    ] {
        value(
            dates.as_ref(),
            |v| date_list(v),
            |_| format!("{name}: invalid date list"),
        )?;
    }
    float("model: ade.workdayHours", a.workday_hours, &WORKDAY_HOURS)?;
    float("model: ade.spanDayShare", a.span_day_share, &SPAN_DAY_SHARE)?;
    invalid(
        "model: ade.headlessSettingSources",
        a.headless_setting_sources.as_ref(),
        setting_sources,
    )
}

fn sections_of_data(patch: &model::SettingsPatch) -> Result<(), String> {
    if let Some(size) = patch.data.as_ref().and_then(|d| d.default_page_size)
        && !page_size(size)
    {
        return Err(format!("model: data.defaultPageSize: invalid value {size}"));
    }
    if let Some(c) = &patch.cache {
        number("model: cache.l2BudgetMb", c.l2_budget_mb, &L2_BUDGET_MB)?;
    }
    if let Some(a) = &patch.api {
        invalid(
            "model: api.httpVersion",
            a.http_version.as_ref(),
            http_version,
        )?;
        number(
            "model: api.requestTimeoutMs",
            a.request_timeout_ms,
            &REQUEST_TIMEOUT_MS,
        )?;
        number(
            "model: api.maxResponseMb",
            a.max_response_mb,
            &MAX_RESPONSE_MB,
        )?;
        number("model: api.maxRedirects", a.max_redirects, &MAX_REDIRECTS)?;
    }
    if let Some(d) = &patch.db_mcp {
        invalid(
            "model: dbMcp.execUnknown",
            d.exec_unknown.as_ref(),
            exec_unknown,
        )?;
        number(
            "model: dbMcp.keptRetentionMinutes",
            d.kept_retention_minutes,
            &KEPT_RETENTION_MINUTES,
        )?;
    }
    Ok(())
}

/// The sections after `dbMcp`.
pub(crate) fn after_exec(patch: &model::SettingsPatch) -> Result<(), String> {
    match &patch.agent {
        Some(a) => invalid(
            "appsettings: agent.provider",
            a.provider.as_ref(),
            provider_id,
        ),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn refused(patch: &str) -> String {
        let patch: model::SettingsPatch = serde_json::from_str(patch).unwrap();
        before_exec(&patch)
            .and_then(|()| after_exec(&patch))
            .unwrap_err()
    }

    #[test]
    fn the_first_refused_leaf_is_named() {
        assert_eq!(
            refused(r#"{"agent":{"provider":"X"},"appearance":{"rowDensity":"wide"}}"#),
            "appsettings: appearance.rowDensity: invalid value \"wide\""
        );
        assert_eq!(
            refused(r#"{"ade":{"workdayHours":0.5}}"#),
            "model: ade.workdayHours: out of range value 0.5"
        );
        assert_eq!(
            refused(r#"{"ade":{"offDays":["2026-1-01"]}}"#),
            "model: ade.offDays: invalid date list"
        );
        assert_eq!(
            refused(r#"{"agent":{"provider":"9x"}}"#),
            "appsettings: agent.provider: invalid value \"9x\""
        );
    }
}
