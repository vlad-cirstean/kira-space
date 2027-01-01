//! Only the patched leaves, each as its own row.

use kira_service::ServiceError;
use kira_svc_store::Connection;
use kira_wire::model;
use serde::Serialize;

use crate::leaves::put;
use crate::sql;

fn patched(
    conn: &Connection,
    key: &str,
    value: Option<&impl Serialize>,
) -> Result<(), ServiceError> {
    match value {
        Some(value) => put(conn, sql::SETTINGS_PUT, key, value),
        None => Ok(()),
    }
}

/// Runs inside the caller's transaction.
pub(crate) fn apply(conn: &Connection, patch: &model::SettingsPatch) -> Result<(), ServiceError> {
    if let Some(a) = &patch.appearance {
        patched(conn, "appearance.fontFamily", a.font_family.as_ref())?;
        patched(conn, "appearance.fontSize", a.font_size.as_ref())?;
        patched(conn, "appearance.rowDensity", a.row_density.as_ref())?;
        patched(conn, "appearance.wordWrap", a.word_wrap.as_ref())?;
        patched(conn, "appearance.rowColoring", a.row_coloring.as_ref())?;
        patched(conn, "appearance.inlineBlame", a.inline_blame.as_ref())?;
        patched(conn, "appearance.dateFormat", a.date_format.as_ref())?;
    }
    if let Some(a) = &patch.advanced {
        patched(conn, "advanced.gitLogLevel", a.git_log_level.as_ref())?;
        patched(
            conn,
            "advanced.opLogRetentionDays",
            a.op_log_retention_days.as_ref(),
        )?;
        patched(
            conn,
            "advanced.expensiveQueryRows",
            a.expensive_query_rows.as_ref(),
        )?;
        patched(conn, "advanced.notifyPrompts", a.notify_prompts.as_ref())?;
    }
    if let Some(g) = &patch.git {
        patched(conn, "git.protectedBranches", g.protected_branches.as_ref())?;
        patched(
            conn,
            "git.fetchAutoIntervalMinutes",
            g.fetch_auto_interval_minutes.as_ref(),
        )?;
        // The row is `git.path`, not `git.gitPath`.
        patched(conn, "git.path", g.git_path.as_ref())?;
        patched(conn, "git.graphFontSize", g.graph_font_size.as_ref())?;
    }
    if let Some(a) = &patch.ade {
        patched(conn, "ade.historyDays", a.history_days.as_ref())?;
        patched(conn, "ade.offDays", a.off_days.as_ref())?;
        patched(conn, "ade.workWeekendDays", a.work_weekend_days.as_ref())?;
        patched(conn, "ade.workdayHours", a.workday_hours.as_ref())?;
        patched(conn, "ade.spanDayShare", a.span_day_share.as_ref())?;
        patched(
            conn,
            "ade.headlessSettingSources",
            a.headless_setting_sources.as_ref(),
        )?;
    }
    if let Some(m) = &patch.mobile {
        patched(conn, "mobile.enabled", m.enabled.as_ref())?;
        patched(conn, "mobile.port", m.port.as_ref())?;
        patched(conn, "mobile.agentInput", m.agent_input.as_ref())?;
    }
    if let Some(c) = &patch.capture {
        patched(conn, "capture.enabled", c.enabled.as_ref())?;
        patched(conn, "capture.hotkey", c.hotkey.as_ref())?;
    }
    if let Some(d) = &patch.data {
        patched(conn, "data.defaultPageSize", d.default_page_size.as_ref())?;
    }
    if let Some(c) = &patch.cache {
        patched(conn, "cache.l2BudgetMb", c.l2_budget_mb.as_ref())?;
    }
    if let Some(a) = &patch.api {
        api(conn, a)?;
    }
    if let Some(d) = &patch.db_mcp {
        db_mcp(conn, d)?;
    }
    match &patch.agent {
        Some(a) => agent(conn, a),
        None => Ok(()),
    }
}

fn api(conn: &Connection, a: &model::ApiPatch) -> Result<(), ServiceError> {
    patched(conn, "api.httpVersion", a.http_version.as_ref())?;
    patched(conn, "api.requestTimeoutMs", a.request_timeout_ms.as_ref())?;
    patched(conn, "api.maxResponseMb", a.max_response_mb.as_ref())?;
    patched(conn, "api.sslVerify", a.ssl_verify.as_ref())?;
    patched(conn, "api.followRedirects", a.follow_redirects.as_ref())?;
    patched(conn, "api.maxRedirects", a.max_redirects.as_ref())?;
    patched(conn, "api.disableCookieJar", a.disable_cookie_jar.as_ref())
}

fn db_mcp(conn: &Connection, d: &model::DbMcpPatch) -> Result<(), ServiceError> {
    patched(conn, "dbMcp.serverEnabled", d.server_enabled.as_ref())?;
    patched(conn, "dbMcp.previewResponses", d.preview_responses.as_ref())?;
    patched(conn, "dbMcp.focusOnApproval", d.focus_on_approval.as_ref())?;
    patched(conn, "dbMcp.execTool", d.exec_tool.as_ref())?;
    patched(conn, "dbMcp.execDefaults", d.exec_defaults.as_ref())?;
    patched(conn, "dbMcp.execReview", d.exec_review.as_ref())?;
    patched(conn, "dbMcp.execUnknown", d.exec_unknown.as_ref())?;
    patched(
        conn,
        "dbMcp.keptRetentionMinutes",
        d.kept_retention_minutes.as_ref(),
    )?;
    patched(conn, "dbMcp.execRules", d.exec_rules.as_ref())
}

fn agent(conn: &Connection, a: &model::AgentPatch) -> Result<(), ServiceError> {
    patched(conn, "agent.provider", a.provider.as_ref())?;
    for (key, value) in [
        ("agent.hermetic", a.hermetic),
        ("agent.keepAwakeWithAgents", a.keep_awake_with_agents),
        ("agent.notifyEnabled", a.notify_enabled),
        ("agent.notifyOnFinished", a.notify_on_finished),
        ("agent.notifyOnNeedsInput", a.notify_on_needs_input),
        ("agent.notifyOnRunEnded", a.notify_on_run_ended),
        ("agent.notifyIncludeMessage", a.notify_include_message),
        ("agent.usageEnabled", a.usage_enabled),
        ("agent.stopGate", a.stop_gate),
        ("agent.confirmTaskCreate", a.confirm_task_create),
        ("agent.stepAgentsSpawn", a.step_agents_spawn),
    ] {
        patched(conn, key, value.as_ref())?;
    }
    Ok(())
}
