//! Script runs: order, what is live, and how a run reads.

use std::collections::HashMap;

use gpui::{App, Context, Entity, Subscription};
use kira_i18n::collate::natural_cmp;
use kira_i18n::format;
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::{automations, common};
use kira_query::client::Keep;
use kira_query::hub;
use kira_query::key::Key;
use kira_query::query::Query;
use kira_ui::controls::BadgeVariant;
use kira_wire::bridge::SCRIPT_RUNS_SERVICE_LIST;
use kira_wire::channels::SCRIPT_RUNS_CHANGED;
use kira_wire::runoutcome::Outcome;
use kira_wire::scriptruns::{ListArgs, Run, Trigger};

use crate::clock::Clock;
use crate::persisted::Persisted;
use crate::stores::Shared;
use crate::tabs::kinds::RunState;
use crate::text::t;

const LIMIT: i64 = 200;

/// The app's script runs: the list read once, and what the channel has told since. Every reader of
/// runs across the app (the status item, the run tabs' badges) shares it.
pub struct RunList {
    listed: Option<Query<Vec<Run>>>,
    /// Newer than the list read.
    pushed: HashMap<String, Run>,
    _subscriptions: Vec<Subscription>,
}

impl RunList {
    pub fn shared(cx: &mut App) -> Entity<Self> {
        Shared::get_or_new(cx, Self::new)
    }

    pub fn try_shared(cx: &App) -> Option<Entity<Self>> {
        Shared::<Self>::try_get(cx)
    }

    fn new(cx: &mut Context<Self>) -> Self {
        let args = ListArgs {
            limit: LIMIT,
            task_id: String::new(),
        };
        let listed = Key::new(SCRIPT_RUNS_SERVICE_LIST, &(args,))
            .ok()
            .map(|key| Query::new(&key, Keep::Idle, cx));
        let mut subscriptions: Vec<Subscription> = listed
            .as_ref()
            .map(|listed| listed.observe(cx))
            .into_iter()
            .collect();
        let weak = cx.entity().downgrade();
        subscriptions.push(hub::subscribe(SCRIPT_RUNS_CHANGED, cx, move |push, cx| {
            if let Ok(run) = push.payload {
                weak.update(cx, |this: &mut Self, cx| {
                    this.pushed.insert(run.id.clone(), run);
                    cx.notify();
                })
                .ok();
            }
        }));
        Self {
            listed,
            pushed: HashMap::new(),
            _subscriptions: subscriptions,
        }
    }

    /// The runs, the ones only the channel told of first.
    pub fn runs<'a>(&'a self, cx: &'a App) -> impl Iterator<Item = &'a Run> {
        let listed = self
            .listed
            .as_ref()
            .and_then(|listed| listed.state(cx).data)
            .map_or(&[][..], Vec::as_slice);
        let fresh = self
            .pushed
            .values()
            .filter(move |run| listed.iter().all(|held| held.id != run.id));
        let held = listed
            .iter()
            .map(|run| self.pushed.get(&run.id).unwrap_or(run));
        fresh.chain(held)
    }

    /// Whether the list read has answered.
    pub fn listed(&self, cx: &App) -> bool {
        self.listed
            .as_ref()
            .is_some_and(|listed| listed.state(cx).data.is_some())
    }

    /// The runs, newest first.
    pub fn newest_first(&self, cx: &App) -> Vec<Run> {
        let mut runs: Vec<Run> = self.runs(cx).cloned().collect();
        runs.sort_by(newest);
        runs
    }

    pub fn state_of(&self, run_id: &str, cx: &App) -> Option<RunState> {
        let run = self.runs(cx).find(|run| run.id == run_id)?;
        RunState::of(&run.state)
    }
}

const SEEN_KEY: &str = "kira.automations.seenRuns";
const SEEN_LIMIT: usize = 200;

/// The runs the person has opened.
pub fn seen_runs(cx: &App) -> Vec<String> {
    Persisted::read(SEEN_KEY, cx).unwrap_or_default()
}

/// Records that the person has opened run `id`: an ended run not listed still wants a look.
pub fn mark_seen(id: &str, cx: &App) {
    let mut seen = seen_runs(cx);
    if seen.iter().any(|held| held == id) {
        return;
    }
    seen.push(id.to_owned());
    let over = seen.len().saturating_sub(SEEN_LIMIT);
    seen.drain(..over);
    if let Err(error) = Persisted::write(SEEN_KEY, &seen, cx) {
        crate::log::warn("runs", "cannot save the seen runs", Some(&error));
    }
}

/// Puts `run` in place of the one with its id, newest first.
pub fn upsert_run(runs: &mut Vec<Run>, run: Run) {
    runs.retain(|r| r.id != run.id);
    runs.insert(0, run);
    runs.sort_by(newest);
}

fn newest(a: &Run, b: &Run) -> std::cmp::Ordering {
    b.created_at
        .cmp(&a.created_at)
        .then_with(|| natural_cmp(&a.id, &b.id))
}

pub fn is_live(run: &Run) -> bool {
    run.state == "running" || run.state == "waiting"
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

/// Who started `run`.
pub fn run_trigger_words(run: &Run, cx: &App) -> String {
    let message = if run.trigger == Trigger::ADE {
        let task = [("task", run.task_title.clone().into())];
        return t(cx, automations::RUN_TRIGGER_ADE_LABEL, &task);
    } else if run.trigger == Trigger::SCHEDULED {
        automations::RUN_TRIGGER_SCHEDULED_LABEL
    } else if run.trigger == Trigger::MCP {
        automations::RUN_TRIGGER_MCP_LABEL
    } else if run.trigger == Trigger::MANUAL {
        automations::OPS_TRIGGER_MANUAL_LABEL
    } else {
        common::MODULE_TERMINAL_LABEL
    };
    t(cx, message, &[])
}

/// Plain-text report to paste to an agent. `tail` is the live terminal's; the stored output tail
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutcomeLine {
    Summary,
    Cost,
    Denied,
    ExitCode,
}

/// The lines a view shows of how a run ended, each only where the run reported it.
pub fn outcome_lines(out: &Outcome, cx: &App) -> Vec<(OutcomeLine, String)> {
    let mut lines = Vec::new();
    if !out.summary.is_empty() {
        lines.push((OutcomeLine::Summary, out.summary.clone()));
    }
    if let Some(usd) = out.cost_usd {
        let cost = format::currency(Clock::locale(cx), usd);
        let line = t(cx, common::COST_LABEL, &[("value", cost.into())]);
        lines.push((OutcomeLine::Cost, line));
    }
    if !out.permission_denials.is_empty() {
        let tools = [("tools", out.permission_denials.join(", ").into())];
        let line = t(cx, automations::RUN_OUTCOME_DENIED_LABEL, &tools);
        lines.push((OutcomeLine::Denied, line));
    }
    if let Some(code) = out.exit_code {
        let code = [("code", code.into())];
        let line = t(cx, automations::RUN_OUTCOME_EXIT_CODE_LABEL, &code);
        lines.push((OutcomeLine::ExitCode, line));
    }
    lines
}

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
