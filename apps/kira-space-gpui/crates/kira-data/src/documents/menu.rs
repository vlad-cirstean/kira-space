//! The right-click menu of a document.

use gpui::{Context, SharedString, Window};
use kira_core::dialogs::context_menu::MenuItem;
use kira_i18n::messages::catalog::{common, studio};

use crate::doc_list::{DocList as _, copy_document_menu};
use crate::documents::DocumentView;
use crate::view::{copy_item, menu_item, on_view, say};

impl DocumentView {
    fn view_item(
        &self,
        id: &'static str,
        label: SharedString,
        cx: &mut Context<Self>,
        run: impl Fn(&mut Self, &mut Context<Self>) + 'static,
    ) -> MenuItem {
        let view = cx.entity().downgrade();
        menu_item(id, label, move |cx| {
            view.update(cx, |view, cx| run(view, cx)).ok();
        })
    }

    /// An entry that says why it is off instead of its name.
    fn gated(
        &self,
        id: &'static str,
        label: SharedString,
        off: Option<SharedString>,
        cx: &mut Context<Self>,
        run: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> MenuItem {
        let view = cx.entity().downgrade();
        let handle = self.window;
        let disabled = off.is_some();
        let run = std::rc::Rc::new(run);
        let mut entry = menu_item(id, off.unwrap_or(label), move |cx| {
            let run = run.clone();
            on_view(view.clone(), handle, cx, move |view, window, cx| {
                run(view, window, cx);
            });
        });
        if let MenuItem::Item { entry, .. } = &mut entry {
            entry.disabled = disabled;
        }
        entry
    }

    pub(super) fn row_menu(&self, row: usize, cx: &mut Context<Self>) -> Vec<MenuItem> {
        let Some(doc) = self.shown.as_ref().and_then(|s| s.docs.get(row)) else {
            return Vec::new();
        };
        let id = doc.id.clone();
        let id_text = doc.id_label.to_string();
        let formats = copy_document_menu(&doc.body, cx);
        let toggled = id.clone();
        let gates = self.gates(cx);
        let edit_off = self.edit_off(&gates, row, cx);
        let edit = self.gated(
            "edit-document",
            say(common::ACTION_EDIT_LABEL, cx),
            edit_off,
            cx,
            move |view, window, cx| view.start_edit(row, window, cx),
        );
        let mut delete = self.gated(
            "delete-document",
            say(common::ACTION_DELETE_LABEL, cx),
            gates.delete,
            cx,
            move |view, window, cx| view.delete(row, window, cx),
        );
        if let MenuItem::Item { danger, .. } = &mut delete {
            *danger = true;
        }
        vec![
            self.view_item(
                "expand-all",
                say(common::ACTION_EXPAND_ALL_LABEL, cx),
                cx,
                |view, cx| view.set_all_open(true, cx),
            ),
            self.view_item(
                "collapse-all",
                say(common::ACTION_COLLAPSE_ALL_LABEL, cx),
                cx,
                |view, cx| view.set_all_open(false, cx),
            ),
            MenuItem::Separator,
            self.view_item(
                "toggle-expanded",
                say(studio::DOCUMENTS_MENU_TOGGLE_EXPANDED_LABEL, cx),
                cx,
                move |view, cx| view.toggle_document(&toggled, cx),
            ),
            MenuItem::Separator,
            formats,
            copy_item(
                "copy-id",
                common::ACTION_COPY_ID_LABEL,
                common::COPY_COPIED_ID_ANNOUNCE,
                move || id_text.clone(),
                cx,
            ),
            MenuItem::Separator,
            edit,
            delete,
        ]
    }
}
