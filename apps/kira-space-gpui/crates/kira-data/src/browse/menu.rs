//! A browse row's menu.

use gpui::{App, Context};
use kira_core::announce::announce;
use kira_core::dialogs::context_menu::{Entry, MenuItem};
use kira_core::shortcuts::ShortcutId;
use kira_core::tabs::OpenTab;
use kira_core::view::dialog_host::run_later;
use kira_i18n::messages::catalog::{common, studio};
use kira_studio::{Connections, objects};
use kira_wire::model::TreeNode;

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
            let mut items = vec![refresh, copy_name];
            if !self.stale(cx) {
                let upload = self.upload_into(node.path.clone());
                items.extend(objects::upload_item(&self.uploads, upload, cx));
            }
            return items;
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
        let mut items = vec![open_here, open_new, copy_name];
        if node.kind == "object" {
            items.extend(self.object_items(&node, cx));
        }
        items
    }

    /// Download and Delete of an object row.
    fn object_items(&self, node: &TreeNode, cx: &mut Context<Self>) -> Vec<MenuItem> {
        let caps = Connections::shared(cx);
        let caps = caps.read(cx);
        let id = &self.connection_id;
        let download = caps.has_cap(id, "fileTransfer");
        let delete = caps.has_cap(id, "canDelete") && !caps.record(id).is_some_and(|r| r.read_only);
        let mut items = Vec::new();
        if download {
            let (view, path) = (cx.entity(), node.path.clone());
            let label = say(common::ACTION_DOWNLOAD_LABEL, cx);
            items.push(MenuItem::Separator);
            items.push(menu_item("download-object", label, move |cx| {
                let path = path.clone();
                view.update(cx, |view, cx| view.download(path, cx));
            }));
        }
        if delete {
            let (view, node) = (cx.entity(), node.clone());
            let stale = self.stale(cx);
            let label = say(common::ACTION_DELETE_LABEL, cx);
            let entry = Entry::new("delete-object", label, "trash");
            let entry = Entry {
                disabled: stale,
                hint: stale.then(|| say(studio::COMMON_CONNECTION_LOST_TOOLTIP, cx)),
                ..entry
            };
            items.push(MenuItem::Separator);
            items.push(MenuItem::action(
                entry,
                Some(ShortcutId::TreeDelete),
                true,
                move |cx| {
                    let (node, view) = (node.clone(), view.clone());
                    let handle = view.read(cx).window;
                    run_later(view.downgrade(), handle, cx, move |view, window, cx| {
                        view.ask_delete(&node, window, cx);
                    });
                },
            ));
        }
        items
    }
}
