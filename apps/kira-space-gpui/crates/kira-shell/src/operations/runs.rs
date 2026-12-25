//! Script runs as rows of the list: a projection of the run list, never an op log record.

use gpui::App;
use jiff::Timestamp;
use kira_core::clock::Clock;
use kira_core::runs::{is_live, run_trigger_words, state_label};
use kira_core::text::t;
use kira_i18n::format;
use kira_i18n::messages::catalog::{automations as msg, common, space};
use kira_wire::oplog::Record;
use kira_wire::scriptruns::Run;

pub(super) const KIND: &str = "automation";
pub(super) const ID_PREFIX: &str = "run:";

pub(super) fn run_id(record: &Record) -> Option<&str> {
    (record.kind == KIND)
        .then(|| record.id.strip_prefix(ID_PREFIX))
        .flatten()
}

fn status(state: &str) -> &'static str {
    match state {
        "running" | "waiting" => "running",
        "done" => "ok",
        "failed" | "blocked" => "error",
        _ => "cancelled",
    }
}

pub(super) fn record(run: &Run, cx: &App) -> Record {
    let started = run.started_at.unwrap_or(run.created_at);
    let outcome = run.outcome.as_ref();
    let error = match outcome {
        Some(out) if run.state != "done" => [out.reason.as_str(), out.last_error.as_str()]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(" \u{b7} "),
        _ => String::new(),
    };
    let command = if run.kind == "smart" {
        &run.prompt
    } else {
        &run.command
    };
    Record {
        id: format!("{ID_PREFIX}{}", run.id),
        started_at: Timestamp::from_millisecond(started)
            .map(|at| at.to_string())
            .unwrap_or_default(),
        duration_ms: run.finished_at.map(|end| end - started),
        category: KIND.into(),
        kind: KIND.into(),
        status: status(&run.state).into(),
        module: "automations".into(),
        trigger: run_trigger_words(run, cx),
        source: run_trigger_words(run, cx),
        subject: run.script_name.clone(),
        command: Some(command.clone()).filter(|c| !c.is_empty()),
        error: Some(error).filter(|e| !e.is_empty()),
        task_id: run.task_id.clone(),
        cancellable: is_live(run),
        ..Record::default()
    }
}

/// The detail rows of a run.
pub(super) fn fields(run: &Run, cx: &App) -> Vec<(String, String)> {
    [
        (common::SCRIPT_LABEL, run.script_name.clone()),
        (
            space::OPERATIONS_FIELD_TRIGGER_LABEL,
            run_trigger_words(run, cx),
        ),
        (space::OPERATIONS_FIELD_CWD_LABEL, run.cwd.clone()),
    ]
    .into_iter()
    .filter(|(_, value)| !value.is_empty())
    .map(|(label, value)| (t(cx, label, &[]), value))
    .collect()
}

/// The state words of a run that ended without doing its work.
pub(super) fn status_note(run: &Run, cx: &App) -> Option<String> {
    matches!(run.state.as_str(), "blocked" | "skipped").then(|| t(cx, state_label(&run.state), &[]))
}

/// The lines of an expanded run; the flag marks the output's.
pub(super) fn detail_lines(run: &Run, cx: &App) -> Vec<(String, bool)> {
    let Some(out) = run.outcome.as_ref() else {
        return Vec::new();
    };
    let mut lines = Vec::new();
    if !out.summary.is_empty() {
        lines.push((out.summary.clone(), false));
    }
    if let Some(usd) = out.cost_usd {
        let cost = format::currency(Clock::locale(cx), usd);
        lines.push((t(cx, common::COST_LABEL, &[("value", cost.into())]), false));
    }
    if !out.permission_denials.is_empty() {
        let tools = out.permission_denials.join(", ");
        let tools = [("tools", tools.into())];
        lines.push((t(cx, msg::RUN_OUTCOME_DENIED_LABEL, &tools), false));
    }
    if let Some(code) = out.exit_code {
        let code = [("code", code.into())];
        lines.push((t(cx, msg::RUN_OUTCOME_EXIT_CODE_LABEL, &code), false));
    }
    lines.extend(
        out.output_tail
            .split('\n')
            .filter(|line| !line.is_empty())
            .map(|line| (line.to_owned(), true)),
    );
    lines
}
