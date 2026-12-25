//! The ADE board, plan, links and sessions.

// Declared ahead of their first use: Cargo denies an unused dependency.
use kira_editor as _;

mod activity;
mod agents;
mod approvals;
mod archived;
mod automations;
mod confirm;
mod draft_editor;
mod forward;
mod header;
mod host_ops;
mod launch;
mod links;
mod main_agents;
mod ops;
mod panel;
mod plan;
mod port;
mod repos;
mod services;
mod sessions;
mod sessions_menu;
mod setup;
mod status;
mod text;
mod workflows;

use std::collections::HashMap;
use std::rc::Rc;

use gpui::{App, AppContext as _, Global};
use kira_core::approvals::ApprovalKind;
use kira_core::slices::{ModuleDef, Slice, StatusItem, StatusSide};
use kira_i18n::messages::catalog::common;
use kira_ui::overlay::ConfirmIds;

/// The test ids the web's ADE confirm dialogs carry.
pub(crate) fn confirm_ids() -> ConfirmIds {
    ConfirmIds {
        dialog: "ade-confirm-dialog".into(),
        confirm: "ade-confirm-yes".into(),
        close: "ade-confirm-close".into(),
        error: "ade-confirm-error".into(),
    }
}

/// The task each window's board has selected, and one asked of it from outside.
#[derive(Default)]
pub struct BoardTasks {
    /// A task per window, with the session of it to bring up.
    asked: HashMap<String, (String, Option<String>)>,
    shown: HashMap<String, String>,
}

impl Global for BoardTasks {}

impl BoardTasks {
    /// The board of `window_key` opens `task_id`, now or once it is first shown.
    pub fn ask(window_key: String, task_id: String, cx: &mut App) {
        cx.default_global::<Self>()
            .asked
            .insert(window_key, (task_id, None));
    }

    /// [`Self::ask`], on the Sessions tab with `session_id` picked.
    fn ask_session(window_key: String, task_id: String, session_id: String, cx: &mut App) {
        cx.default_global::<Self>()
            .asked
            .insert(window_key, (task_id, Some(session_id)));
    }

    pub fn shown(cx: &App) -> HashMap<String, String> {
        cx.try_global::<Self>()
            .map(|tasks| tasks.shown.clone())
            .unwrap_or_default()
    }
}

pub struct AdeSlice;

impl Slice for AdeSlice {
    fn name(&self) -> &'static str {
        "ade"
    }

    fn modules(&self) -> Vec<ModuleDef> {
        let mut module = ModuleDef::new("ade", common::MODULE_AGENTS_LABEL, "robot");
        module.full = true;
        module.tab_strip = false;
        module.main = Some(Rc::new(|slice, window, cx| {
            let key = slice.key.clone();
            let stores = slice.stores.clone();
            cx.new(|cx| plan::PlanView::new(key, stores, window, cx))
                .into()
        }));
        vec![module]
    }

    fn approval_kinds(&self) -> Vec<(&'static str, Rc<dyn ApprovalKind>)> {
        approvals::kinds()
    }

    fn status_items(&self) -> Vec<StatusItem> {
        vec![StatusItem {
            side: StatusSide::Right,
            order: 80,
            view: Rc::new(|win, _, cx| {
                let win = win.clone();
                cx.new(|cx| status::AgentsItem::new(&win, cx)).into()
            }),
        }]
    }
}
