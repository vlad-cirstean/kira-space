//! What a branch row's buttons and menu fixes start.

use gpui::{App, Context, Task, Window, WindowId};
use kira_ade_state::board::rebase::{Fix, RowAction};
use kira_ade_state::sessions::running_orchestrator;
use kira_core::behaviour::action::{AsyncAction, held};
use kira_core::dialogs::context_menu::{Entry, MenuItem};
use kira_core::terminals::{TerminalStore, hand_over};
use kira_core::text::t;
use kira_core::view::toasts::toast_error;
use kira_i18n::{
    Arg,
    messages::catalog::{common, space},
};
use kira_query::client::{self, CallError};
use kira_query::error::error_text;
use kira_wire::bridge::{self, OpenReviewWindowArgs, ReviewAgentMove, ReviewWindowResult};

use super::PlanView;
use super::acts;
use super::menu::{entry, windowed};

impl PlanView {
    pub(super) fn row_action(
        &mut self,
        branch_id: &str,
        action: &RowAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match action {
            RowAction::Act(act) => self.ask_act(act, window, cx),
            RowAction::ForcePush => {
                let id = window.window_handle().window_id();
                self.ask_force_push(branch_id, id, cx);
            }
            RowAction::Start => self.ask_start(branch_id, window, cx),
        }
    }

    pub(crate) fn open_review(
        &mut self,
        branch_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let branch = branch_id.to_string();
        if self
            .reviewing
            .get(&branch)
            .is_some_and(AsyncAction::pending)
        {
            return;
        }
        let id = window.window_handle().window_id();
        let task_id = self.branch_facts(branch_id, cx).map(|facts| facts.0);
        let call = self.review_call(branch_id, task_id.as_deref(), cx);
        self.clear_task_error(task_id.as_deref());
        self.reviewing.entry(branch.clone()).or_default().run(
            cx,
            move |this: &mut Self| this.reviewing.entry(branch.clone()).or_default(),
            |cx| {
                let call = held(cx, call, |_, _| {});
                async move { Ok(call.await) }
            },
            move |result, this, cx| {
                if let Err(error) = result {
                    this.refused_for_task(task_id, &error, id, cx);
                }
            },
        );
    }

    /// Opens the review window, taking the task's running orchestrator along when this window
    /// holds its terminal.
    fn review_call(
        &self,
        branch_id: &str,
        task_id: Option<&str>,
        cx: &mut Context<Self>,
    ) -> Task<Result<ReviewWindowResult, CallError>> {
        let (branch_id, window_key) = (branch_id.to_string(), self.window_key.clone());
        let store = TerminalStore::shared(cx);
        let agent = task_id.and_then(|task_id| {
            running_orchestrator(&self.sessions(cx), task_id)
                .filter(|s| store.read(cx).session(&s.terminal_id).is_some())
                .map(|s| (s.id.clone(), s.terminal_id.clone()))
        });
        cx.spawn(async move |_, cx| {
            let args = OpenReviewWindowArgs {
                branch_id,
                window_key,
                agent: None,
            };
            if let Some((session_id, terminal_id)) = agent {
                let (mut args, id) = (args.clone(), terminal_id.clone());
                let moved = hand_over(
                    &store,
                    &terminal_id,
                    cx,
                    move |payload, cx| {
                        args.agent = Some(ReviewAgentMove {
                            session_id,
                            terminal_id: id,
                            terminal: payload,
                        });
                        open_call(args, cx)
                    },
                    |result: &ReviewWindowResult| result.agent_moved,
                )
                .await;
                if let Some(result) = moved {
                    return result;
                }
            }
            cx.update(|cx| open_call(args, cx)).await
        })
    }

    /// Awaits `call`; a refusal shows on the panel of the task, else as a toast.
    pub(crate) fn run_for_task<T: 'static>(
        &mut self,
        task_id: Option<String>,
        call: impl IntoFuture<Output = Result<T, CallError>, IntoFuture: 'static> + 'static,
        window: WindowId,
        cx: &mut Context<Self>,
    ) {
        self.clear_task_error(task_id.as_deref());
        cx.spawn(async move |this, cx| {
            let Err(error) = call.await else { return };
            this.update(cx, |this, cx| {
                this.refused_for_task(task_id, &error, window, cx);
            })
            .ok();
        })
        .detach();
    }

    fn clear_task_error(&mut self, task_id: Option<&str>) {
        if let Some(task_id) = task_id {
            self.panel.sessions.clear_error(task_id);
        }
    }

    fn refused_for_task(
        &mut self,
        task_id: Option<String>,
        error: &CallError,
        window: WindowId,
        cx: &mut Context<Self>,
    ) {
        match task_id {
            Some(task_id) => self.fail_task(task_id, error_text(error), cx),
            None => toast_error(window, error_text(error), cx),
        }
    }

    /// Selects the task and says on its panel what was refused.
    pub(crate) fn fail_task(&mut self, task_id: String, message: String, cx: &mut Context<Self>) {
        self.selected = Some(task_id.clone());
        self.panel.sessions.set_error(task_id, message);
        cx.notify();
    }

    /// The fixes of a row's menu, or one greyed item saying there is none.
    pub(super) fn fix_menu(&self, branch_id: &str, fixes: &[Fix], cx: &App) -> Vec<MenuItem> {
        let view = self.view.clone();
        let Some(view) = view.upgrade() else {
            return Vec::new();
        };
        if fixes.is_empty() {
            let mut none = entry(
                "ade-fix-none",
                t(cx, space::ADE_BOARD_FIX_MENU_NONE_LABEL, &[]),
            );
            none.disabled = true;
            return vec![MenuItem::item(none, |_| {})];
        }
        let item_of = |fix: &Fix| {
            let branch = branch_id.to_string();
            let entry: Entry = match fix {
                Fix::Merge { target, stale } => {
                    let message = if *stale {
                        space::ADE_BOARD_FIX_MENU_RE_MERGE_LABEL
                    } else {
                        space::ADE_BOARD_FIX_MENU_MERGE_LABEL
                    };
                    let label = t(cx, message, &[("target", Arg::Text(target.clone()))]);
                    entry(format!("ade-fix-merge-{target}"), label)
                }
                Fix::Act(act) => {
                    let mut row = entry(format!("ade-fix-{}", act.id), acts::label(act, cx));
                    row.disabled = act.disabled;
                    row.hint = Some(acts::tip(act, cx).into());
                    row
                }
                Fix::ForcePush => entry("ade-fix-force-push", t(cx, common::FORCE_PUSH_LABEL, &[])),
            };
            let fix = fix.clone();
            windowed(&view, entry, move |this, window, cx| match &fix {
                Fix::Merge { target, .. } => this.ask_merge(&branch, target, window, cx),
                Fix::Act(act) => this.ask_act(act, window, cx),
                Fix::ForcePush => this.row_action(&branch, &RowAction::ForcePush, window, cx),
            })
        };
        fixes.iter().map(item_of).collect()
    }
}

fn open_call(
    args: OpenReviewWindowArgs,
    cx: &mut App,
) -> impl Future<Output = Result<ReviewWindowResult, CallError>> + use<> {
    client::call(bridge::ADE_TASK_SERVICE_OPEN_REVIEW_WINDOW, (args,), cx).wait()
}
