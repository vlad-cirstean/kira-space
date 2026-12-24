//! The run list: order, what is live, and how a run reads.

use std::collections::HashMap;

use gpui::App;
use kira_core::clock::Clock;
use kira_core::text::t;
use kira_i18n::collate::natural_cmp;
use kira_i18n::format;
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::{automations, common};
use kira_ui::controls::BadgeVariant;
use kira_wire::scriptruns::{Run, Trigger};

/// Puts `run` in place of the one with its id, newest first.
pub fn upsert_run(runs: &mut Vec<Run>, run: Run) {
    runs.retain(|r| r.id != run.id);
    runs.insert(0, run);
    runs.sort_by(|a, b| {
        b.created_at
            .cmp(&a.created_at)
            .then_with(|| natural_cmp(&a.id, &b.id))
    });
}

pub fn is_live(run: &Run) -> bool {
    run.state == "running" || run.state == "waiting"
}

pub fn live_runs(runs: &[Run]) -> Vec<&Run> {
    runs.iter().filter(|r| is_live(r)).collect()
}

/// The newest running run of each script; `runs` newest first.
pub fn live_by_script(runs: &[Run]) -> HashMap<&str, &Run> {
    let mut out = HashMap::new();
    for run in runs.iter().filter(|r| r.state == "running") {
        out.entry(run.script_id.as_str()).or_insert(run);
    }
    out
}

pub fn state_label(state: &str) -> Message {
    match state {
        "running" => common::STATE_RUNNING_STATUS,
        "done" => common::STATE_SUCCEEDED_STATUS,
        "failed" => common::STATE_FAILED_STATUS,
        "cancelled" => common::CANCELLED_STATUS,
        "blocked" => common::NEEDS_YOU_STATUS,
        "waiting" => common::STATE_WAITING_FOR_YOU_STATUS,
        _ => common::SKIPPED_STATUS,
    }
}

pub fn state_variant(state: &str) -> BadgeVariant {
    match state {
        "running" => BadgeVariant::Info,
        "done" => BadgeVariant::Ok,
        "failed" => BadgeVariant::Error,
        "blocked" | "waiting" => BadgeVariant::Warn,
        _ => BadgeVariant::Default,
    }
}

/// Time since the start, fixed once finished; empty for a run that ended without a finish time.
pub fn elapsed_text(run: &Run, now_ms: i64) -> String {
    let start = run.started_at.unwrap_or(run.created_at);
    let end = run
        .finished_at
        .or_else(|| (run.state == "running").then_some(now_ms));
    end.map_or_else(String::new, |end| format::elapsed((end - start) as f64))
}

/// Who started a listed run, for the triggers its row names.
pub fn run_trigger_note(run: &Run, cx: &App) -> Option<String> {
    let message = if run.trigger == Trigger::ADE {
        let task = [("task", run.task_title.clone().into())];
        return Some(t(cx, automations::RUN_TRIGGER_ADE_LABEL, &task));
    } else if run.trigger == Trigger::SCHEDULED {
        automations::RUN_TRIGGER_SCHEDULED_LABEL
    } else if run.trigger == Trigger::MCP {
        automations::RUN_TRIGGER_MCP_LABEL
    } else {
        return None;
    };
    Some(t(cx, message, &[]))
}

/// Plain-text report to paste to an agent. `tail` is the live terminal's; the stored output tail
/// stands in once the tab is gone.
pub fn run_report(run: &Run, tail: &str, cx: &App) -> String {
    let value = |message, value: &str| t(cx, message, &[("value", value.into())]);
    let state = t(cx, state_label(&run.state), &[]);
    let out = run.outcome.as_ref();
    let mut lines = vec![
        value(
            automations::RUN_REPORT_SCRIPT_LABEL,
            run.script_name.as_str(),
        ),
        if run.kind == "smart" {
            value(automations::RUN_REPORT_MODEL_LABEL, &run.model)
        } else {
            value(common::COMMAND_LABEL, &run.command)
        },
        value(automations::RUN_REPORT_FOLDER_LABEL, &run.cwd),
    ];
    lines.push(match out.filter(|o| !o.reason.is_empty()) {
        Some(o) => t(
            cx,
            automations::RUN_REPORT_RESULT_REASON_LABEL,
            &[
                ("state", state.into()),
                ("reason", o.reason.as_str().into()),
            ],
        ),
        None => t(
            cx,
            automations::RUN_REPORT_RESULT_LABEL,
            &[("state", state.into())],
        ),
    });
    if let Some(out) = out {
        if !out.summary.is_empty() {
            lines.push(value(automations::RUN_REPORT_SUMMARY_LABEL, &out.summary));
        }
        if let Some(usd) = out.cost_usd {
            let cost = format::currency(Clock::locale(cx), usd);
            lines.push(value(automations::RUN_REPORT_COST_LABEL, &cost));
        }
        if !out.permission_denials.is_empty() {
            let denied = out.permission_denials.join(", ");
            lines.push(value(automations::RUN_REPORT_DENIED_TOOLS_LABEL, &denied));
        }
        if let Some(code) = out.exit_code {
            let code = [("value", code.into())];
            lines.push(t(cx, automations::RUN_REPORT_EXIT_CODE_LABEL, &code));
        }
        if !out.last_error.is_empty() {
            lines.push(value(
                automations::RUN_REPORT_LAST_ERROR_LABEL,
                &out.last_error,
            ));
        }
    }
    let output = if tail.is_empty() {
        out.map_or("", |o| o.output_tail.as_str())
    } else {
        tail
    };
    if !output.is_empty() {
        lines.push(String::new());
        lines.push(t(cx, automations::RUN_REPORT_LAST_OUTPUT_LABEL, &[]));
        lines.push(output.to_owned());
    }
    lines.join("\n")
}
