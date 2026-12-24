//! A browse row's menu.

use gpui::{App, Context};
use kira_core::announce::announce;
use kira_core::dialogs::context_menu::{Entry, MenuItem};
use kira_core::shortcuts::ShortcutId;
use kira_core::tabs::OpenTab;
use kira_i18n::messages::catalog::common;

use super::BrowseView;
use crate::view::{menu_item, say};

impl BrowseView {
    pub(super) fn menu(&mut self, path: &str, cx: &mut Context<Self>) -> Vec<MenuItem> {
        let Some(node) = self.node(path).cloned() else {
            return Vec::new();
        };
        let copy_name = {
            let name = node.name.clone();
            let said = say(common::COPY_COPIED_NAME_ANNOUNCE, cx);
            let entry = Entry::new("copy-name", say(common::ACTION_COPY_NAME_LABEL, cx), "copy");
            MenuItem::action(entry, Some(ShortcutId::TreeCopyName), false, move |cx| {
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(name.clone()));
                announce(said.clone(), cx);
            })
        };
        if node.has_children {
            let view = cx.entity();
            let refresh = menu_item(
                "refresh",
                say(common::ACTION_REFRESH_LABEL, cx),
                move |cx| view.update(cx, |view, cx| view.load(true, cx)),
            );
            return vec![refresh, copy_name];
        }
        let open = |id: &'static str, label, reuse, shortcut| {
            let (tabs, connection_id, path) = (
                self.tabs.clone(),
                self.connection_id.clone(),
                node.path.clone(),
            );
            let entry = Entry::new(id, label, kira_studio::glossary::node_icon(&node.kind));
            MenuItem::action(entry, shortcut, false, move |cx: &mut App| {
                let tab = OpenTab {
                    kind: crate::keyvalue::KIND.to_owned(),
                    connection_id: Some(connection_id.clone()),
                    path: path.clone(),
                    state: kira_wire::Json::Null,
                    workspace_id: None,
                    reuse,
                    preview: false,
                    preview_cohort: false,
                    replace: None,
                };
                tabs.update(cx, |tabs, cx| {
                    tabs.open(tab, cx);
                });
            })
        };
        let open_here = open(
            "open",
            say(common::ACTION_OPEN_LABEL, cx),
            true,
            Some(ShortcutId::TreeOpen),
        );
        let open_new = open(
            "open-new-tab",
            say(common::ACTION_OPEN_IN_NEW_TAB_LABEL, cx),
            false,
            None,
        );
        vec![open_here, open_new, copy_name]
    }
}
