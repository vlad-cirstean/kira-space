//! Archiving a task: the risk read first, then the question that fits it.

use gpui::{App, AppContext as _, Context, Window, WindowId};
use kira_ade_state::dialog::at_risk;
use kira_core::behaviour::action::AsyncAction;
use kira_core::dialogs::confirm::{Question, Run};
use kira_core::text::t;
use kira_core::view::confirm::ask;
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, space};
use kira_query::client;
use kira_query::error::error_text;
use kira_wire::adewire::{ArchiveRisk, ArchiveTaskArgs, BranchRisk, TaskArgs};
use kira_wire::bridge;

use super::PlanView;
use crate::ops::OpKind;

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
    pub(crate) fn request_archive(
        &mut self,
        task_id: String,
        title: String,
        confirm: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // One per task, its risk read included.
        let reading = self.reading_risk.get(&task_id);
        if self.running(OpKind::Archive, &task_id) || reading.is_some_and(AsyncAction::pending) {
            return;
        }
        let args = TaskArgs {
            task_id: task_id.clone(),
        };
        let call = client::call(bridge::ADE_TASK_SERVICE_ARCHIVE_RISK, (args,), cx);
        let key = task_id.clone();
        self.reading_risk.entry(key.clone()).or_default().run(
            cx,
            move |this: &mut Self| this.reading_risk.entry(key.clone()).or_default(),
            |cx| {
                let read = cx.spawn_in(window, async move |this, cx| {
                    let risk = call.await.map_err(|error| error_text(&error));
                    this.update_in(cx, |this, window, cx| {
                        let id = window.window_handle().window_id();
                        match risk {
                            Ok(risk) if this.refuse_blocked(&task_id, &risk, cx) => {}
                            Ok(risk) if risk.branches.iter().any(at_risk) => {
                                this.ask_archive(&task_id, &risk.branches, window, cx);
                            }
                            Ok(_) if confirm => this.confirm_archive(task_id, &title, id, cx),
                            Ok(_) => this.archive_now(task_id, id, cx),
                            Err(message) => this.fail_task(task_id, message, cx),
                        }
                    })
                    .ok();
                });
                async move {
                    read.await;
                    Ok(())
                }
            },
            |(), _, _| {},
        );
    }

    /// A blocked branch is an error.
    fn refuse_blocked(
        &mut self,
        task_id: &str,
        risk: &ArchiveRisk,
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
        self.fail_task(task_id.to_string(), message, cx);
        true
    }

    fn confirm_archive(
        &mut self,
        task_id: String,
        title: &str,
        window: WindowId,
        cx: &mut Context<Self>,
    ) {
        let question = Question::danger(
            t(cx, space::ADE_ARCHIVE_CONFIRM_TITLE, &[]),
            t(
                cx,
                space::ADE_ARCHIVE_CONFIRM_BODY,
                &[("title", Arg::Text(title.to_string()))],
            ),
            t(cx, space::COMMON_ARCHIVE_LABEL, &[]),
        );
        let view = cx.weak_entity();
        ask(question, window, cx, move |cx| {
            view.update(cx, |this, cx| this.archive_now(task_id, window, cx))
                .ok();
        });
    }

    fn archive_now(&mut self, task_id: String, window: WindowId, cx: &mut Context<Self>) {
        self.run_archive(task_id, &[], window, cx);
    }

    /// The write, behind a chip on its task.
    pub(super) fn run_archive(
        &mut self,
        task_id: String,
        risk: &[BranchRisk],
        window: WindowId,
        cx: &mut Context<Self>,
    ) {
        let run = archive(task_id.clone(), risk);
        let target = task_id.clone();
        self.run_op(OpKind::Archive, task_id, &target, window, |cx| run(cx), cx);
    }
}
