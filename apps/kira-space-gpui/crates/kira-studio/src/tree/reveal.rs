//! The tab menu's way back to a tab's row in the project panel.

use gpui::App;
use kira_core::actions::{Actions, ShowProjectPanel};
use kira_core::dialogs::context_menu::{Entry, MenuItem};
use kira_core::text::t;
use kira_i18n::messages::catalog::studio;
use kira_wire::model::TabRecord;

use super::Tree;

/// What every Studio tab kind adds to its tab's menu.
pub fn reveal_menu(tab: &TabRecord, cx: &App) -> Vec<MenuItem> {
    let Some(connection_id) = tab.connection_id.clone() else {
        return Vec::new();
    };
    let path = tab.path.clone();
    let entry = Entry {
        id: "reveal-in-project-panel".into(),
        label: t(cx, studio::TABS_REVEAL_IN_PROJECT_LABEL, &[]).into(),
        icon: Some("target".into()),
        ..Entry::default()
    };
    vec![MenuItem::item(entry, move |cx| {
        // A hidden panel has no mounted tree to scroll.
        if let Some(window) = cx.active_window() {
            Actions::run(ShowProjectPanel, window, cx);
        }
        Tree::shared(cx).update(cx, |tree, cx| tree.reveal_path(&connection_id, &path, cx));
    })]
}
