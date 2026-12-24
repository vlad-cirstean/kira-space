//! The right-click menu of a document.

use gpui::{App, ClipboardItem, Context, Pixels, Point, SharedString, Window};
use kira_core::announce::announce;
use kira_core::dialogs::context_menu::{Entry, MenuItem};
use kira_core::view::overlays::OverlayRegistry;
use kira_i18n::messages::catalog::{common, studio};
use kira_studio::{beautify, document};

use crate::documents::DocumentView;
use crate::view::{on_view, say};

fn item(id: &'static str, label: SharedString, run: impl Fn(&mut App) + 'static) -> MenuItem {
    let entry = Entry {
        id: id.into(),
        label,
        ..Entry::default()
    };
    MenuItem::item(entry, run)
}

impl DocumentView {
    /// A copy changes nothing on screen, so it is announced.
    fn copy_item(
        &self,
        id: &'static str,
        label: SharedString,
        said: SharedString,
        text: impl Fn() -> String + 'static,
    ) -> MenuItem {
        item(id, label, move |cx| {
            cx.write_to_clipboard(ClipboardItem::new_string(text()));
            announce(said.clone(), cx);
        })
    }

    fn view_item(
        &self,
        id: &'static str,
        label: SharedString,
        cx: &mut Context<Self>,
        run: impl Fn(&mut Self, &mut Context<Self>) + 'static,
    ) -> MenuItem {
        let view = cx.entity().downgrade();
        item(id, label, move |cx| {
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
        let mut entry = item(id, off.unwrap_or(label), move |cx| {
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

    fn row_menu(&self, row: usize, cx: &mut Context<Self>) -> Vec<MenuItem> {
        let Some(doc) = self.shown.as_ref().and_then(|s| s.docs.get(row)) else {
            return Vec::new();
        };
        let (id, body) = (doc.id.clone(), doc.body.clone());
        let id_text = doc.id_label.to_string();
        let format = |id, label, said, to: fn(&str) -> String| {
            let body = body.clone();
            self.copy_item(id, label, said, move || to(&body))
        };
        let formats = vec![
            format(
                "copy-plain-json",
                say(studio::COPY_PLAIN_JSON_LABEL, cx),
                say(studio::COPY_PLAIN_JSON_ANNOUNCE, cx),
                document::plain_json,
            ),
            format(
                "copy-document",
                say(studio::COPY_SHELL_MODE_LABEL, cx),
                say(studio::COPY_SHELL_MODE_ANNOUNCE, cx),
                document::shell_text,
            ),
            format(
                "copy-as-json",
                say(studio::COPY_CANONICAL_JSON_LABEL, cx),
                say(studio::COPY_CANONICAL_JSON_ANNOUNCE, cx),
                beautify::pretty_json,
            ),
            format(
                "copy-relaxed-json",
                say(studio::COPY_RELAXED_JSON_LABEL, cx),
                say(studio::COPY_RELAXED_JSON_ANNOUNCE, cx),
                document::relaxed_text,
            ),
        ];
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
            MenuItem::Submenu {
                entry: Entry {
                    id: "copy-document-submenu".into(),
                    label: say(studio::COPY_DOCUMENT_LABEL, cx),
                    ..Entry::default()
                },
                items: formats,
            },
            self.copy_item(
                "copy-id",
                say(common::ACTION_COPY_ID_LABEL, cx),
                say(common::COPY_COPIED_ID_ANNOUNCE, cx),
                move || id_text.clone(),
            ),
            MenuItem::Separator,
            edit,
            delete,
        ]
    }

    pub(super) fn open_menu(
        &mut self,
        row: usize,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.selected = Some(row);
        let items = self.row_menu(row, cx);
        if let Some(overlays) = OverlayRegistry::of(window.window_handle().window_id(), cx) {
            overlays
                .menu
                .update(cx, |menu, cx| menu.open_at(at, items, None, cx));
        }
        cx.notify();
    }
}
