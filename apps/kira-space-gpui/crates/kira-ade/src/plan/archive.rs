//! Archiving a task: the risk read first, then the question that fits it.

use gpui::{App, AppContext as _, Context, Window, WindowId};
use kira_ade_state::dialog::at_risk;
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

/// Deletes the worktrees; a token per dirty one refuses a worktree changed since it was read.
pub(super) fn archive(task_id: String, risk: &[BranchRisk]) -> Run {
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
    /// `confirm` asks before a clean task goes; the turns that cleared the risk need no asking.
    pub(super) fn request_archive(
        &mut self,
        task_id: String,
        title: String,
        confirm: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let args = TaskArgs {
            task_id: task_id.clone(),
        };
        let call = client::call(bridge::ADE_TASK_SERVICE_ARCHIVE_RISK, (args,), cx);
        cx.spawn_in(window, async move |this, cx| {
            let risk = call.await.map_err(|error| error_text(&error));
            this.update_in(cx, |this, window, cx| {
                let id = window.window_handle().window_id();
                match risk {
                    Ok(risk) if this.refuse_blocked(&risk, id, cx) => {}
                    Ok(risk) if risk.branches.iter().any(at_risk) => {
                        this.ask_archive(&task_id, &risk.branches, window, cx);
                    }
                    Ok(_) if confirm => this.confirm_archive(task_id, &title, id, cx),
                    Ok(_) => this.archive_now(task_id, id, cx),
                    Err(message) => this.toast_error(id, message, cx),
                }
            })
            .ok();
        })
        .detach();
    }

    /// A blocked branch is an error.
    fn refuse_blocked(
        &mut self,
        risk: &ArchiveRisk,
        window: WindowId,
        cx: &mut Context<Self>,
    ) -> bool {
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
        if blocked.is_empty() {
            return false;
        }
        let message = t(
            cx,
            space::ADE_FLOW_CANT_ARCHIVE_ERROR,
            &[("parts", Arg::Text(blocked.join("; ")))],
        );
        self.toast_error(window, message, cx);
        true
    }

    fn confirm_archive(
        &mut self,
        task_id: String,
        title: &str,
        window: WindowId,
        cx: &mut Context<Self>,
    ) {
        let question = Question {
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
        };
        if let Some(overlays) = OverlayRegistry::of(window, cx) {
            overlays
                .confirm
                .update(cx, |confirm, cx| confirm.ask(question, |_, _| {}, cx));
        }
    }

    fn archive_now(&mut self, task_id: String, window: WindowId, cx: &mut Context<Self>) {
        let done = archive(task_id, &[])(cx);
        cx.spawn(async move |this, cx| {
            if let Err(message) = done.await {
                this.update(cx, |this, cx| this.toast_error(window, message, cx))
                    .ok();
            }
        })
        .detach();
    }
}
