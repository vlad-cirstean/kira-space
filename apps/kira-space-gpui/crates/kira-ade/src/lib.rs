//! The ADE board, plan, links and sessions.

// Declared ahead of their first use: Cargo denies an unused dependency.
use kira_editor as _;

mod confirm;
mod ops;
mod plan;
mod text;

use std::rc::Rc;

use gpui::AppContext as _;
use kira_core::slices::{ModuleDef, Slice};
use kira_i18n::messages::catalog::common;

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
            cx.new(|cx| plan::PlanView::new(key, window, cx)).into()
        }));
        vec![module]
    }
}
