//! Writes that run behind a chip on their task: the dialog closes at once, a failure toasts.

use kira_core::view::confirm::ask;
use kira_core::view::toasts::toast_error;
use std::collections::HashMap;
use std::future::Future;

use gpui::{App, Context, IntoElement, Task, WindowId};
use kira_core::dialogs::confirm::Question;
use kira_core::oplog::OpLog;
use kira_core::stores::Shared;
use kira_core::text::t;
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, git, space};
use kira_query::client;
use kira_query::error::error_text;
use kira_ui::controls::{BadgeVariant, badge};
use kira_wire::adewire::BranchArgs;
use kira_wire::bridge;
use kira_wire::oplog::Record;

use crate::plan::PlanView;

/// An op shorter than this answered its caller itself; a toast would repeat it.
const SLOW_OP_MS: i64 = 2000;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum OpKind {
    ForcePush,
    AttachBranch,
    SetBranch,
    RemoveBranch,
    RemoveRepo,
    Archive,
    AgentApproval,
    AgentReconcile,
    /// Of one session: the op's target.
    RestartSession,
    CloseSession,
    Launch,
}

impl OpKind {
    fn name(self) -> &'static str {
        match self {
            Self::ForcePush => "forcePush",
            Self::AttachBranch => "attachBranch",
            Self::SetBranch => "setBranch",
            Self::RemoveBranch => "removeBranch",
            Self::RemoveRepo => "removeRepo",
            Self::Archive => "archive",
            Self::AgentApproval => "agentApproval",
            Self::AgentReconcile => "agentReconcile",
            Self::RestartSession => "restartSession",
            Self::CloseSession => "closeSession",
            Self::Launch => "launch",
        }
    }

    fn loading(self, cx: &App) -> String {
        let message = match self {
            Self::ForcePush => git::TOOLBAR_FORCE_PUSHING_LOADING,
            Self::AttachBranch => space::ADE_OPS_ATTACH_BRANCH_LOADING,
            Self::SetBranch => space::ADE_OPS_SET_BRANCH_LOADING,
            Self::RemoveBranch => space::ADE_OPS_REMOVE_BRANCH_LOADING,
            Self::RemoveRepo => space::ADE_OPS_REMOVE_REPO_LOADING,
            Self::Archive => space::ADE_OPS_ARCHIVE_LOADING,
            Self::AgentApproval => space::ADE_OPS_AGENT_APPROVAL_LOADING,
            Self::AgentReconcile => space::ADE_OPS_AGENT_RECONCILE_LOADING,
            Self::RestartSession => space::ADE_OPS_RESTART_SESSION_LOADING,
            Self::CloseSession => space::ADE_OPS_CLOSE_SESSION_LOADING,
            Self::Launch => space::ADE_OPS_LAUNCH_LOADING,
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
pub(crate) struct Ops {
    mine: Vec<Op>,
    /// Running backend agent ops of the op log, by record id.
    agent: HashMap<String, (OpKind, String)>,
}

/// The chip of a running op.
pub(crate) fn chip(kind: OpKind, cx: &App) -> impl IntoElement + use<> {
    badge("ade-op-status")
        .variant(BadgeVariant::Info)
        .icon("loading")
        .attr("op", kind.name())
        .label(kind.loading(cx))
}

/// The chip a backend record shows; a new backend op is one arm.
fn agent_kind(record: &Record) -> Option<OpKind> {
    if record.task_id.is_empty() || record.category != "agent" {
        return None;
    }
    match record.kind.as_str() {
        "agentApproval" => Some(OpKind::AgentApproval),
        "agentReconcile" => Some(OpKind::AgentReconcile),
        _ => None,
    }
}

impl PlanView {
    pub(crate) fn running(&self, kind: OpKind, target: &str) -> bool {
        let id = format!("{}:{target}", kind.name());
        self.ops.mine.iter().any(|op| op.id == id)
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
        if self.ops.mine.iter().any(|op| op.id == id) {
            return;
        }
        let work = work(cx);
        let done = id.clone();
        let task = cx.spawn(async move |this, cx| {
            let result = work.await;
            this.update(cx, |this, cx| {
                this.ops.mine.retain(|op| op.id != done);
                if let Err(message) = result {
                    toast_error(window, message, cx);
                }
                cx.notify();
            })
            .ok();
        });
        self.ops.mine.push(Op {
            id,
            kind,
            task_id,
            _task: task,
        });
        cx.notify();
    }

    pub(crate) fn op_chip(&self, task_id: &str, cx: &App) -> Option<impl IntoElement + use<>> {
        let mine = self.ops.mine.iter().find(|op| op.task_id == task_id);
        let kind = mine.map(|op| op.kind).or_else(|| {
            let mut agent = self.ops.agent.values();
            agent.find(|(_, task)| task == task_id).map(|(k, _)| *k)
        })?;
        Some(chip(kind, cx))
    }

    /// Follows the op log: an op already finished when first seen is never tracked, so a restart
    /// replays no toast. Only a failure past the slow mark toasts, and an approval wait never.
    pub(crate) fn mirror_ops(&mut self, window: WindowId, cx: &mut Context<Self>) {
        let Some(log) = Shared::<OpLog>::try_get(cx) else {
            return;
        };
        let records = &log.read(cx).records;
        let mut running = HashMap::new();
        let mut failed = Vec::new();
        for record in records {
            let Some(kind) = agent_kind(record) else {
                continue;
            };
            if record.status == "running" {
                running.insert(record.id.clone(), (kind, record.task_id.clone()));
            } else if self.ops.agent.contains_key(&record.id)
                && record.status != "ok"
                && kind != OpKind::AgentApproval
                && record.duration_ms.unwrap_or(0) >= SLOW_OP_MS
            {
                failed.push((kind, record.error.clone().filter(|e| !e.is_empty())));
            }
        }
        // A cleared log drops a running op's record: its chip ends without a toast.
        if running != self.ops.agent {
            self.ops.agent = running;
            cx.notify();
        }
        for (kind, error) in failed {
            let message = error.unwrap_or_else(|| kind.loading(cx));
            toast_error(window, message, cx);
        }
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
        let question = Question::danger(
            t(cx, space::ADE_FORCE_PUSH_CONFIRM_TITLE, &[]),
            body,
            t(cx, common::FORCE_PUSH_LABEL, &[]),
        );
        let view = cx.weak_entity();
        ask(question.ids(crate::confirm_ids()), window, cx, move |cx| {
            view.update(cx, start).ok();
        });
    }
}
