//! Archiving a task: the risk read first, then the question that fits it.

use gpui::{App, AppContext as _, Context, WindowId};
use kira_core::dialogs::confirm::{Question, Run, Tone};
use kira_core::text::t;
use kira_core::view::overlays::OverlayRegistry;
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, space};
use kira_query::client;
use kira_query::error::error_text;
use kira_wire::adewire::{ArchiveRisk, ArchiveTaskArgs, BranchRisk, TaskArgs};
use kira_wire::bridge;

use super::PlanView;
use crate::text::count;

fn blocked_reason(reason: &str, cx: &App) -> String {
    let message = match reason {
        "notAWorktree" => space::ADE_FLOW_NOT_AWORKTREE_STATUS,
        "mainWorktree" => space::ADE_FLOW_MAIN_WORKTREE_STATUS,
        "currentWorktree" => space::ADE_FLOW_CURRENT_WORKTREE_STATUS,
        "openInAnotherWindow" => common::OPEN_ELSEWHERE_TOOLTIP,
        "locked" => space::ADE_FLOW_LOCKED_STATUS,
        other => return other.to_string(),
    };
    t(cx, message, &[])
}

fn at_risk(branch: &BranchRisk) -> bool {
    !branch.dirty.is_empty() || branch.unmerged > 0
}

/// Deletes the worktrees; a token per dirty one refuses a worktree changed since it was read.
fn archive(task_id: String, risk: &[BranchRisk]) -> Run {
    let discard_tokens = risk
        .iter()
        .filter(|r| !r.dirty_token.is_empty())
        .map(|r| (r.branch_id.clone(), r.dirty_token.clone()))
        .collect();
    let args = ArchiveTaskArgs {
        task_id,
        discard_tokens,
    };
    Box::new(move |cx: &mut App| {
        let call = client::call(bridge::ADE_TASK_SERVICE_ARCHIVE_TASK, (args,), cx);
        cx.background_spawn(async move { call.await.map_err(|error| error_text(&error)) })
    })
}

impl PlanView {
    pub(super) fn request_archive(
        &mut self,
        task_id: String,
        title: String,
        window: WindowId,
        cx: &mut Context<Self>,
    ) {
        let args = TaskArgs {
            task_id: task_id.clone(),
        };
        let call = client::call(bridge::ADE_TASK_SERVICE_ARCHIVE_RISK, (args,), cx);
        cx.spawn(async move |this, cx| {
            let risk = call.await.map_err(|error| error_text(&error));
            this.update(cx, |this, cx| match risk {
                Ok(risk) => this.confirm_archive(task_id, &title, risk, window, cx),
                Err(message) => this.toast_error(window, message, cx),
            })
            .ok();
        })
        .detach();
    }

    /// A blocked branch is an error; work at risk is named before it is deleted.
    fn confirm_archive(
        &mut self,
        task_id: String,
        title: &str,
        risk: ArchiveRisk,
        window: WindowId,
        cx: &mut Context<Self>,
    ) {
        let board = self.board(cx);
        let name = |branch_id: &str| {
            board
                .as_ref()
                .and_then(|b| b.branches.iter().find(|b| b.id == branch_id))
                .map_or_else(|| branch_id.to_string(), |b| b.name.clone())
        };
        let blocked: Vec<String> = risk
            .branches
            .iter()
            .filter(|r| !r.blocked.is_empty())
            .map(|r| format!("{}: {}", name(&r.branch_id), blocked_reason(&r.blocked, cx)))
            .collect();
        if !blocked.is_empty() {
            let message = t(
                cx,
                space::ADE_FLOW_CANT_ARCHIVE_ERROR,
                &[("parts", Arg::Text(blocked.join("; ")))],
            );
            self.toast_error(window, message, cx);
            return;
        }
        let facts: Vec<String> = risk
            .branches
            .iter()
            .filter(|r| at_risk(r))
            .map(|r| {
                let mut facts = Vec::new();
                if !r.dirty.is_empty() {
                    facts.push(t(
                        cx,
                        space::ADE_AGENT_DIALOG_RISK_UNCOMMITTED_LABEL,
                        &[("count", count(r.dirty.len()))],
                    ));
                }
                if r.unmerged > 0 {
                    facts.push(t(
                        cx,
                        space::ADE_AGENT_DIALOG_RISK_UNMERGED_LABEL,
                        &[(
                            "count",
                            count(usize::try_from(r.unmerged).unwrap_or_default()),
                        )],
                    ));
                }
                format!("{}: {}", name(&r.branch_id), facts.join(", "))
            })
            .collect();
        let question = if facts.is_empty() {
            Question {
                title: t(cx, space::ADE_ARCHIVE_CONFIRM_TITLE, &[]),
                message: t(
                    cx,
                    space::ADE_ARCHIVE_CONFIRM_BODY,
                    &[("title", Arg::Text(title.to_string()))],
                ),
                confirm_label: t(cx, space::COMMON_ARCHIVE_LABEL, &[]),
                tone: Tone::Danger,
                secondary_label: String::new(),
                run: Some(archive(task_id, &[])),
            }
        } else {
            Question {
                title: t(cx, space::ADE_AGENT_DIALOG_ARCHIVE_TITLE, &[]),
                message: facts.join("\n"),
                confirm_label: t(cx, space::ADE_AGENT_DIALOG_DELETE_ANYWAY_LABEL, &[]),
                tone: Tone::Danger,
                secondary_label: String::new(),
                run: Some(archive(task_id, &risk.branches)),
            }
        };
        if let Some(overlays) = OverlayRegistry::of(window, cx) {
            overlays
                .confirm
                .update(cx, |confirm, cx| confirm.ask(question, |_, _| {}, cx));
        }
    }
}
