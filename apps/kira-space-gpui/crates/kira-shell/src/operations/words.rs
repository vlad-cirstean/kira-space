//! What the panel prints for a record.

use gpui::App;
use kira_core::clock::Clock;
use kira_core::text::t;
use kira_editor::EditorLanguage;
use kira_i18n::format::{self, NameStyle};
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::{common, space, studio, workbench};
use kira_i18n::{Arg, Translator};
use kira_studio::Connections;
use kira_studio::sql::SqlDialect;
use kira_wire::oplog::{Record, Step};

pub(super) fn module_name(id: &str, cx: &App) -> String {
    let message = match id {
        "git" => common::MODULE_GIT_LABEL,
        "ade" => space::OPERATIONS_MODULE_NAME_ADE_LABEL,
        "files" => common::MODULE_FILES_LABEL,
        "vscode" => space::OPERATIONS_MODULE_NAME_VSCODE_LABEL,
        "app" => space::OPERATIONS_MODULE_NAME_APP_LABEL,
        "automations" => common::MODULE_AUTOMATIONS_LABEL,
        "database" => common::MODULE_CONNECTIONS_LABEL,
        "exec" => studio::SETTINGS_NAV_STUDIO_MCP_EXEC_LABEL,
        _ => return id.to_owned(),
    };
    t(cx, message, &[])
}

pub(super) fn is_db(record: &Record) -> bool {
    record.category == "db"
}

pub(super) fn connection_name(id: &str, connections: &Connections) -> Option<String> {
    connections.record(id).map(|c| c.name.clone())
}

pub(super) fn source(record: &Record, cx: &App) -> String {
    if !is_db(record) {
        return record.source.clone();
    }
    let who = if record.source == "mcp" {
        common::MCP_LABEL
    } else {
        common::USER_LABEL
    };
    t(cx, who, &[])
}

pub(super) fn status_label(status: &str) -> Message {
    match status {
        "running" => common::STATE_RUNNING_STATUS,
        "error" => workbench::OP_LOG_ERROR_STATUS,
        "cancelled" => common::CANCELLED_STATUS,
        _ => common::STATE_SUCCEEDED_STATUS,
    }
}

/// An exec run ends for good when stopped, so its action reads Stop; the rest cancel.
pub(super) fn cancel_label(record: &Record, cx: &App) -> String {
    let label = if record.category == "exec" {
        common::ACTION_STOP_LABEL
    } else {
        common::ACTION_CANCEL_LABEL
    };
    t(cx, label, &[])
}

pub(super) fn status_note(record: &Record, cx: &App) -> Option<String> {
    if record.category == "exec" && record.status == "cancelled" {
        return Some(t(cx, space::ADE_ACTIVITY_STOPPED_STATUS, &[]));
    }
    (record.repeat > 1).then(|| {
        let count = [("count", Arg::Count(record.repeat))];
        t(cx, space::OPERATIONS_REPEAT_LABEL, &count)
    })
}

/// Milliseconds as the formatters take them; 49 days saturate.
pub(super) fn float_ms(ms: i64) -> f64 {
    f64::from(u32::try_from(ms.max(0)).unwrap_or(u32::MAX))
}

pub(super) fn millis(duration: Option<i64>) -> Option<f64> {
    duration.map(float_ms)
}

/// The clock of an op started today, else its day and minute.
pub(super) fn started(record: &Record, cx: &App) -> (i64, String) {
    let now = Clock::now(cx);
    let mut at = now;
    if let Ok(parsed) = record.started_at.parse() {
        at = parsed;
    }
    let zone = Clock::zone(cx);
    let (then, today) = (zone.to_datetime(at), zone.to_datetime(now));
    let clock = format!("{:02}:{:02}", then.hour(), then.minute());
    let words = if then.date() == today.date() {
        format!("{clock}:{:02}", then.second())
    } else {
        let month = format::month_names(Clock::locale(cx), NameStyle::Short)
            .and_then(|names| {
                names
                    .into_iter()
                    .nth(usize::from(then.month().unsigned_abs()) - 1)
            })
            .unwrap_or_default();
        format!("{month} {} {clock}", then.day())
    };
    (at.as_millisecond(), words)
}

pub(super) fn step_text(step: &Step, tr: &Translator, cx: &App) -> String {
    let duration = millis(step.duration_ms).map_or_else(String::new, |ms| format::duration(tr, ms));
    match step.exit_code {
        None => t(
            cx,
            common::DOT_PAIR_LABEL,
            &[
                ("first", step.argv.clone().into()),
                ("second", duration.into()),
            ],
        ),
        Some(exit) => t(
            cx,
            space::OPERATIONS_STEP_LABEL,
            &[
                ("argv", step.argv.clone().into()),
                ("exit", Arg::from(exit)),
                ("duration", duration.into()),
            ],
        ),
    }
}

/// What "Copy details" writes.
pub(super) fn details(
    record: &Record,
    connections: &Connections,
    tr: &Translator,
    cx: &App,
) -> String {
    let mut parts = vec![record.command.clone().unwrap_or_default()];
    if is_db(record) {
        parts.push(record.error.clone().unwrap_or_default());
        let id = record.connection_id.as_deref().unwrap_or_default();
        parts.push(connection_name(id, connections).unwrap_or_default());
        parts.push(record.path.clone().unwrap_or_default());
    } else {
        parts.extend(record.steps.iter().map(|step| step_text(step, tr, cx)));
        parts.extend(record.steps.iter().filter_map(|step| step.stderr.clone()));
        parts.push(record.error.clone().unwrap_or_default());
    }
    parts.retain(|part| !part.is_empty());
    parts.join("\n")
}

/// The language a database op's command is in; `None` where it is not a console command.
pub(super) fn code_language(record: &Record, connections: &Connections) -> Option<EditorLanguage> {
    if !is_db(record) || matches!(record.kind.as_str(), "http" | "preconnect" | "exec") {
        return None;
    }
    let kind = &connections.record(record.connection_id.as_deref()?)?.kind;
    let sql = SqlDialect::of_kind(kind).is_some();
    Some(EditorLanguage::of_connection(kind, sql))
}

/// The labels of [`fields`] whose values are code.
pub(super) fn code_labels(cx: &App) -> Vec<String> {
    [
        studio::OPERATIONS_FIELD_PATH_LABEL,
        space::REPO_CONFIG_REPOSITORY_LABEL,
        common::TASK_LABEL,
    ]
    .into_iter()
    .map(|label| t(cx, label, &[]))
    .collect()
}

/// The labelled values of an expanded op, empty ones left out.
pub(super) fn fields(
    record: &Record,
    connections: &Connections,
    cx: &App,
) -> Vec<(String, String)> {
    let trigger = space::OPERATIONS_FIELD_TRIGGER_LABEL;
    let id = record.connection_id.as_deref().unwrap_or_default();
    let fields: Vec<(Message, String)> = if is_db(record) {
        vec![
            (
                common::FIELD_CONNECTION_LABEL,
                connection_name(id, connections).unwrap_or_else(|| record.subject.clone()),
            ),
            (
                studio::OPERATIONS_FIELD_PATH_LABEL,
                record.path.clone().unwrap_or_default(),
            ),
            (common::FIELD_SOURCE_LABEL, source(record, cx)),
            (
                common::FIELD_ROWS_LABEL,
                record.rows.map(|r| r.to_string()).unwrap_or_default(),
            ),
        ]
    } else if record.category == "exec" {
        vec![
            (common::FIELD_KIND_LABEL, record.kind.clone()),
            (common::FIELD_SUBJECT_LABEL, record.subject.clone()),
            (common::TASK_LABEL, record.task_id.clone()),
            (trigger, record.trigger.clone()),
        ]
    } else {
        vec![
            (
                space::OPERATIONS_MODULE_LABEL,
                module_name(&record.module, cx),
            ),
            (trigger, record.trigger.clone()),
            (common::FIELD_SOURCE_LABEL, record.source.clone()),
            (
                space::REPO_CONFIG_REPOSITORY_LABEL,
                record.repo_root.clone(),
            ),
            (common::TASK_LABEL, record.subject.clone()),
            (
                space::OPERATIONS_FIELD_CATEGORY_LABEL,
                record.category.clone(),
            ),
        ]
    };
    labelled(fields, cx)
}

/// The detail rows with a value, each under its label's words.
pub(super) fn labelled(
    fields: impl IntoIterator<Item = (Message, String)>,
    cx: &App,
) -> Vec<(String, String)> {
    fields
        .into_iter()
        .filter(|(_, value)| !value.is_empty())
        .map(|(label, value)| (t(cx, label, &[]), value))
        .collect()
}
