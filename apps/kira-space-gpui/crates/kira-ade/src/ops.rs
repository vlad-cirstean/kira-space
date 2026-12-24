//! Writes that run behind a chip on their task: the dialog closes at once, a failure toasts.

use std::future::Future;
use std::rc::Rc;

use gpui::{App, Context, IntoElement, Task, WindowId};
use kira_core::text::t;
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, git, space};
use kira_query::client;
use kira_query::error::error_text;
use kira_ui::controls::{BadgeVariant, badge};
use kira_wire::adewire::BranchArgs;
use kira_wire::bridge;

use crate::confirm::{Question, Yes};
use crate::plan::PlanView;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum OpKind {
    ForcePush,
    AttachBranch,
    Archive,
}

impl OpKind {
    fn name(self) -> &'static str {
        match self {
            Self::ForcePush => "forcePush",
            Self::AttachBranch => "attachBranch",
            Self::Archive => "archive",
        }
    }

    fn loading(self, cx: &App) -> String {
        let message = match self {
            Self::ForcePush => git::TOOLBAR_FORCE_PUSHING_LOADING,
            Self::AttachBranch => space::ADE_OPS_ATTACH_BRANCH_LOADING,
            Self::Archive => space::ADE_OPS_ARCHIVE_LOADING,
        };
        t(cx, message, &[])
    }
}

struct Op {
    /// One op per id.
    id: String,
    kind: OpKind,
    task_id: String,
    _task: Task<()>,
}

#[derive(Default)]
pub(crate) struct Ops(Vec<Op>);

impl PlanView {
    pub(crate) fn running(&self, kind: OpKind, target: &str) -> bool {
        let id = format!("{}:{target}", kind.name());
        self.ops.0.iter().any(|op| op.id == id)
    }

    /// Runs `work` unless the op of `target` is running.
    pub(crate) fn run_op<F>(
        &mut self,
        kind: OpKind,
        task_id: String,
        target: &str,
        window: WindowId,
        work: impl FnOnce(&mut Context<Self>) -> F,
        cx: &mut Context<Self>,
    ) where
        F: Future<Output = Result<(), String>> + 'static,
    {
        let id = format!("{}:{target}", kind.name());
        if self.ops.0.iter().any(|op| op.id == id) {
            return;
        }
        let work = work(cx);
        let done = id.clone();
        let task = cx.spawn(async move |this, cx| {
            let result = work.await;
            this.update(cx, |this, cx| {
                this.ops.0.retain(|op| op.id != done);
                if let Err(message) = result {
                    this.toast_error(window, message, cx);
                }
                cx.notify();
            })
            .ok();
        });
        self.ops.0.push(Op {
            id,
            kind,
            task_id,
            _task: task,
        });
        cx.notify();
    }

    pub(crate) fn op_chip(&self, task_id: &str, cx: &App) -> Option<impl IntoElement + use<>> {
        let op = self.ops.0.iter().find(|op| op.task_id == task_id)?;
        Some(
            badge("ade-op-status")
                .variant(BadgeVariant::Info)
                .icon("loading")
                .attr("op", op.kind.name())
                .label(op.kind.loading(cx)),
        )
    }
}

impl PlanView {
    /// Asks, then pushes over the remote branch.
    pub(crate) fn ask_force_push(
        &mut self,
        branch_id: &str,
        window: WindowId,
        cx: &mut Context<Self>,
    ) {
        let Some((task_id, name, repo)) = self.branch_facts(branch_id, cx) else {
            return;
        };
        let body = t(
            cx,
            space::ADE_FORCE_PUSH_CONFIRM_BODY,
            &[("branch", Arg::Text(name)), ("repo", Arg::Text(repo))],
        );
        let branch_id = branch_id.to_string();
        let start = move |this: &mut Self, cx: &mut Context<Self>| {
            let args = BranchArgs {
                branch_id: branch_id.clone(),
            };
            this.run_op(
                OpKind::ForcePush,
                task_id.clone(),
                &branch_id,
                window,
                |cx| {
                    let call = client::call(bridge::ADE_TASK_SERVICE_FORCE_PUSH, (args,), cx);
                    async move {
                        let done = call.await.map_err(|error| error_text(&error))?;
                        match done.error {
                            None => Ok(()),
                            Some(error) => Err(match error.remote_message {
                                Some(remote) if !remote.is_empty() => {
                                    format!("{} · {remote}", error.message)
                                }
                                _ => error.message,
                            }),
                        }
                    }
                },
                cx,
            );
        };
        self.ask(
            Question {
                title: t(cx, space::ADE_FORCE_PUSH_CONFIRM_TITLE, &[]),
                body,
                yes: t(cx, common::FORCE_PUSH_LABEL, &[]),
                danger: true,
                run: Yes::Start(Rc::new(start)),
            },
            cx,
        );
    }
}
