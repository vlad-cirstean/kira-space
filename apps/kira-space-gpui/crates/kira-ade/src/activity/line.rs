//! One line per task event, worded as the web words it.

use gpui::App;
use kira_i18n::Arg;
use kira_wire::adewire::{TimelineActor, TimelineEvent};

use crate::text::{keyed, keyed_with};

fn line(key: &str, args: &[(&str, &str)], cx: &App) -> String {
    let args: Vec<(&str, Arg)> = args
        .iter()
        .map(|(name, value)| (*name, Arg::Text((*value).to_string())))
        .collect();
    keyed_with(key, &args, cx)
}

fn counted(key: &str, name: &str, count: i64, cx: &App) -> String {
    keyed_with(key, &[(name, Arg::Count(count))], cx)
}

pub(super) fn actor(actor: &TimelineActor, cx: &App) -> String {
    if !actor.name.is_empty() {
        return actor.name.clone();
    }
    match actor.role.as_str() {
        "orchestrator" => keyed("space.ade.orchestrator.badge.label", cx),
        "user" => keyed("common.picker.you.label", cx),
        role => keyed(&format!("space.ade.timeline.actor.{role}.label"), cx),
    }
}

/// `mcp__server__tool` reads `tool (server)`.
pub(crate) fn tool_label(name: &str) -> String {
    name.strip_prefix("mcp__")
        .and_then(|rest| rest.split_once("__"))
        .map_or_else(
            || name.to_string(),
            |(server, tool)| format!("{tool} ({server})"),
        )
}

fn finish(e: &TimelineEvent, cx: &App) -> String {
    if e.step.is_empty() {
        return keyed("space.ade.timeline.kind.stepFinish.label", cx);
    }
    let key = match (e.decision.as_str(), e.outcome.as_str()) {
        ("accept", _) => "space.ade.timeline.decision.accept.label",
        ("skip", _) => "space.ade.timeline.decision.skip.label",
        (_, "failed") => "space.ade.timeline.kind.stepFailed.label",
        (_, "skipped") => "space.ade.timeline.kind.stepSkipped.label",
        _ => "space.ade.timeline.kind.stepDone.label",
    };
    line(key, &[("step", &e.step)], cx)
}

fn message(e: &TimelineEvent, cx: &App) -> String {
    let request = match e.request.as_str() {
        "rebase" => Some("space.ade.timeline.kind.kiraRequestRebase.label"),
        "queue" => Some("space.ade.timeline.kind.kiraRequestQueue.label"),
        "changeBase" => Some("space.ade.timeline.kind.kiraRequestChangeBase.label"),
        "review" => Some("space.ade.timeline.kind.kiraRequestReview.label"),
        "approve" => Some("space.ade.timeline.kind.kiraRequestApprove.label"),
        "ciFailed" => Some("space.ade.timeline.kind.kiraNoticeCiFailed.label"),
        "changesRequested" => Some("space.ade.timeline.kind.kiraNoticeChangesRequested.label"),
        "approved" => Some("space.ade.timeline.kind.kiraNoticeApproved.label"),
        "conflicts" => Some("space.ade.timeline.kind.kiraNoticeConflicts.label"),
        _ => None,
    };
    if let Some(key) = request {
        let args = [
            ("branch", Arg::Text(e.branch.clone())),
            ("count", Arg::Count(e.count)),
        ];
        return keyed_with(key, &args, cx);
    }
    let key = if e.finish_of.is_empty() {
        "space.ade.timeline.kind.message.label"
    } else {
        "space.ade.timeline.kind.messageFinish.label"
    };
    line(key, &[("to", &e.to), ("text", &e.text)], cx)
}

fn session(e: &TimelineEvent, cx: &App) -> String {
    let who = if e.agent.is_empty() {
        keyed("space.ade.orchestrator.badge.label", cx)
    } else {
        e.agent.clone()
    };
    let key = match e.kind.as_str() {
        "session.start" if e.resumed => "space.ade.timeline.kind.sessionResume.label",
        "session.start" => "space.ade.timeline.kind.sessionStart.label",
        "session.finished" if !e.tool.is_empty() => {
            let tool = tool_label(&e.tool);
            return line(
                "space.ade.timeline.kind.sessionFinishedTool.label",
                &[("who", &who), ("tool", &tool)],
                cx,
            );
        }
        "session.finished" => "space.ade.timeline.kind.sessionFinished.label",
        "session.input" => "space.ade.timeline.kind.sessionInput.label",
        "session.compact" if e.reminder == "compact" => {
            "space.ade.timeline.kind.sessionCompactReminder.label"
        }
        "session.compact" => "space.ade.timeline.kind.sessionCompact.label",
        _ if e.ended == "crashed" => {
            let args = [("who", Arg::Text(who)), ("code", Arg::Count(e.code))];
            return keyed_with("space.ade.timeline.kind.sessionCrashed.label", &args, cx);
        }
        _ if e.ended == "exited" => "space.ade.timeline.kind.sessionEnded.label",
        _ => "space.ade.timeline.kind.sessionClosed.label",
    };
    line(key, &[("who", &who)], cx)
}

fn change_request(e: &TimelineEvent, cx: &App) -> String {
    let number = ("number", Arg::Count(e.number));
    let branch = ("branch", Arg::Text(e.branch.clone()));
    match e.kind.as_str() {
        "pr.open" => keyed_with(
            "space.ade.timeline.kind.prOpen.label",
            &[number, branch],
            cx,
        ),
        "pr.merge" => keyed_with("space.ade.timeline.kind.prMerge.label", &[number], cx),
        "pr.change" => {
            let key = match e.status.as_str() {
                "approved" => "space.ade.timeline.kind.prApproved.label",
                "changesRequested" => "space.ade.timeline.kind.prChangesRequested.label",
                _ => "space.ade.timeline.kind.prClosed.label",
            };
            keyed_with(key, &[number], cx)
        }
        _ => {
            let key = if e.status == "failed" {
                "space.ade.timeline.kind.ciFailed.label"
            } else {
                "space.ade.timeline.kind.ciPassed.label"
            };
            keyed_with(key, &[branch], cx)
        }
    }
}

fn names(e: &TimelineEvent) -> String {
    let names: Vec<&str> = e.steps.iter().map(|s| s.name.as_str()).collect();
    names.join(", ")
}

pub(super) fn event(e: &TimelineEvent, cx: &App) -> String {
    let step = ("step", e.step.as_str());
    let to = ("to", e.to.as_str());
    match e.kind.as_str() {
        "steps.set" if !e.step.is_empty() => line(
            "space.ade.timeline.kind.substepsSet.label",
            &[step, ("names", &names(e))],
            cx,
        ),
        "steps.set" => line(
            "space.ade.timeline.kind.stepsSet.label",
            &[("names", &names(e))],
            cx,
        ),
        "step.enter" => line("space.ade.timeline.kind.stepEnter.label", &[step], cx),
        "step.finish" => finish(e, cx),
        "step.goto" if e.decision == "sendBack" => line(
            "space.ade.timeline.decision.sendBack.label",
            &[("step", &e.to)],
            cx,
        ),
        "step.goto" if !e.from.is_empty() => line(
            "space.ade.timeline.kind.stepGotoFrom.label",
            &[("from", &e.from), to],
            cx,
        ),
        "step.goto" => line("space.ade.timeline.kind.stepGoto.label", &[to], cx),
        "workflow.pick" => line(
            "space.ade.timeline.kind.workflowPick.label",
            &[("workflow", &e.workflow)],
            cx,
        ),
        // Events from before the text field keep their words in `status`.
        "status.set" => match [&e.text, &e.status].into_iter().find(|s| !s.is_empty()) {
            Some(status) => line(
                "space.ade.timeline.kind.statusSet.label",
                &[("status", status)],
                cx,
            ),
            None => keyed("space.ade.timeline.kind.statusCleared.label", cx),
        },
        "spawn" => {
            let spawn = e.spawn.as_ref();
            let name = spawn.map_or("", |s| s.name.as_str());
            let agent = spawn.map_or_else(String::new, |s| {
                [&s.provider, &s.model, &s.effort]
                    .into_iter()
                    .filter(|part| !part.is_empty())
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(" ")
            });
            line(
                "space.ade.timeline.kind.spawn.label",
                &[("name", name), ("agent", &agent)],
                cx,
            )
        }
        "restart" => counted(
            "space.ade.timeline.kind.restart.label",
            "attempt",
            e.attempt.max(1),
            cx,
        ),
        "session.start" | "session.end" | "session.finished" | "session.input"
        | "session.compact" => session(e, cx),
        "reminder.sent" if e.reminder == "sync" => {
            keyed("space.ade.timeline.kind.reminderSentSync.label", cx)
        }
        "reminder.sent" => line(
            "space.ade.timeline.kind.reminderSentStep.label",
            &[step],
            cx,
        ),
        "pr.open" | "pr.merge" | "pr.change" | "ci.change" => change_request(e, cx),
        "stop.reminder" if e.reminder == "sync" => {
            keyed("space.ade.timeline.kind.stopReminderSync.label", cx)
        }
        "stop.reminder" => line(
            "space.ade.timeline.kind.stopReminderStep.label",
            &[step],
            cx,
        ),
        "auto.accept" => line(
            "space.ade.timeline.kind.autoCreate.label",
            &[("title", &e.title)],
            cx,
        ),
        "push" => line(
            "git.op.pushed.announce",
            &[("branch", &e.branch), ("remote", &e.target)],
            cx,
        ),
        "kind.change" => keyed("space.ade.timeline.kind.kindChange.label", cx),
        "sandbox.denied" => line(
            "space.ade.timeline.kind.sandboxDenied.label",
            &[("op", &e.op), ("target", &e.target)],
            cx,
        ),
        "sandbox.set" => {
            let sandbox = e.sandbox.as_ref();
            line(
                "space.ade.timeline.kind.sandboxSet.label",
                &[
                    ("access", sandbox.map_or("off", |s| &s.access)),
                    ("network", sandbox.map_or("on", |s| &s.network)),
                ],
                cx,
            )
        }
        "sandbox.ack" => keyed("space.ade.timeline.kind.sandboxAck.label", cx),
        "divergence" => line("space.ade.timeline.decision.divergence.label", &[step], cx),
        "message" => message(e, cx),
        other => other.to_string(),
    }
}

/// The codicon of an event; a failed step or CI change and a crashed session read as errors.
pub(super) fn icon(kind: &str, record: Option<&TimelineEvent>) -> &'static str {
    if let Some(e) = record {
        if kind == "step.finish" && !e.outcome.is_empty() {
            return match e.outcome.as_str() {
                "failed" => "error",
                "skipped" => "circle-slash",
                "partial" => "pie-chart",
                _ => "check",
            };
        }
        if e.status == "failed" || e.ended == "crashed" {
            return "error";
        }
    }
    match kind {
        "created" => "add",
        "branch" => "git-branch",
        "artifact" => "link",
        "steps.set" => "list-ordered",
        "step.enter" => "arrow-right",
        "step.goto" => "arrow-swap",
        "step.finish" | "sandbox.ack" => "check",
        "workflow.pick" => "type-hierarchy",
        "status.set" => "tag",
        "divergence" => "git-compare",
        "spawn" => "rocket",
        "restart" => "refresh",
        "stop.reminder" | "reminder.sent" => "bell",
        "auto.accept" => "check-all",
        "kind.change" | "pr.open" | "pr.change" => "git-pull-request",
        "push" => "cloud-upload",
        "sandbox.denied" | "sandbox.set" => "shield",
        "message" => "mail",
        "session.start" => "play",
        "session.end" => "debug-stop",
        "session.input" => "question",
        "session.compact" => "fold",
        "pr.merge" => "git-merge",
        _ => "pass",
    }
}
