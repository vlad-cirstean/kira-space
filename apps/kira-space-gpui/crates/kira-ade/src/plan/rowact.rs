//! What a branch row's buttons and menu fixes start.

use gpui::{App, Context, Window};
use kira_ade_state::board::rebase::{Fix, RowAction};
use kira_core::dialogs::context_menu::{Entry, MenuItem};
use kira_core::text::t;
use kira_core::view::toasts::toast_error;
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, space};
use kira_query::client;
use kira_query::error::error_text;
use kira_wire::bridge::{self, OpenReviewWindowArgs};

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

    pub(super) fn open_review(
        &mut self,
        branch_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let args = OpenReviewWindowArgs {
            branch_id: branch_id.to_string(),
            window_key: self.window_key.clone(),
            agent: None,
        };
        let id = window.window_handle().window_id();
        let call = client::call(bridge::ADE_TASK_SERVICE_OPEN_REVIEW_WINDOW, (args,), cx);
        cx.spawn(async move |this, cx| {
            if let Err(error) = call.await {
                this.update(cx, |_, cx| toast_error(id, error_text(&error), cx))
                    .ok();
            }
        })
        .detach();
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
