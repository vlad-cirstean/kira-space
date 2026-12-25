//! A document result of the console: the shared list, closed until opened.

use std::rc::Rc;

use gpui::prelude::*;
use gpui::{AnyElement, App, ClipboardItem, Context, Pixels, Point, Window, div};
use kira_core::announce::announce;
use kira_core::dialogs::context_menu::{Entry, MenuItem};
use kira_core::view::overlays::open_menu;
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::{common, studio};
use kira_studio::document::{CopyAll, copy_all};
use kira_ui::controls::empty_state;
use kira_ui::mark;

use super::ConsoleView;
use crate::console::run::Documents;
use crate::doc_list::{self, Doc, DocList, ListState, copy_document_menu};
use crate::view::{menu_item, say};

impl ConsoleView {
    fn documents(&self) -> Option<&Documents> {
        self.run.results.active().and_then(|r| r.page.documents())
    }

    /// The page rows drawn: all of them, or what the search leaves.
    pub(super) fn document_rows(&self) -> Vec<usize> {
        let count = self.documents().map_or(0, |d| d.docs.len());
        self.find.filtered().unwrap_or_else(|| (0..count).collect())
    }

    pub(super) fn document_result(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let count = self.documents().map_or(0, |d| d.docs.len());
        let rows = self.document_rows();
        let body =
            no_rows(count, &rows, cx).unwrap_or_else(|| doc_list::inset_list(self, rows, cx));
        in_grid(body)
    }

    pub(super) fn open_all_documents(&mut self, open: bool, cx: &mut Context<Self>) {
        let rows = self.document_rows();
        let Some(docs) = self.docs() else {
            return;
        };
        let ids = rows.iter().filter_map(|&row| docs.get(row));
        if let Some(state) = self.list_state_mut() {
            state.set_all(open, ids.map(|d| d.id.as_str()));
        }
        cx.notify();
    }

    /// Every drawn document at once, read as the entry is picked.
    fn copy_all_menu(&self, cx: &mut Context<Self>) -> MenuItem {
        let docs = self.docs().unwrap_or_default();
        let rows = Rc::new(self.document_rows());
        let entry = |id: &'static str, label: Message, said: Message, format: CopyAll| {
            let (docs, rows, said) = (docs.clone(), rows.clone(), say(said, cx));
            menu_item(id, say(label, cx), move |cx| {
                let bodies: Vec<&str> = rows
                    .iter()
                    .filter_map(|&row| Some(docs.get(row)?.body.as_str()))
                    .collect();
                let text = copy_all(format, &bodies);
                cx.write_to_clipboard(ClipboardItem::new_string(text));
                announce(said.clone(), cx);
            })
        };
        MenuItem::Submenu {
            entry: Entry {
                id: "copy-all-submenu".into(),
                label: say(common::ACTION_COPY_ALL_LABEL, cx),
                ..Entry::default()
            },
            items: vec![
                entry(
                    "copy-all-plain-json",
                    studio::COPY_PLAIN_JSON_LABEL,
                    studio::COPY_PLAIN_JSON_ANNOUNCE,
                    CopyAll::Plain,
                ),
                entry(
                    "copy-all-shell",
                    studio::COPY_SHELL_MODE_LABEL,
                    studio::COPY_SHELL_MODE_ANNOUNCE,
                    CopyAll::Shell,
                ),
                entry(
                    "copy-all-as-json",
                    studio::COPY_CANONICAL_JSON_LABEL,
                    studio::COPY_CANONICAL_JSON_ANNOUNCE,
                    CopyAll::Canonical,
                ),
                entry(
                    "copy-all-relaxed-json",
                    studio::COPY_RELAXED_JSON_LABEL,
                    studio::COPY_RELAXED_JSON_ANNOUNCE,
                    CopyAll::Relaxed,
                ),
            ],
        }
    }
}

impl DocList for ConsoleView {
    const ROW: &'static str = "console-result-doc-row";

    fn docs(&self) -> Option<Rc<Vec<Doc>>> {
        self.documents().map(|d| d.docs.clone())
    }

    fn list_state(&self) -> Option<&ListState> {
        self.lists.get(&self.run.results.active()?.seq)
    }

    fn list_state_mut(&mut self) -> Option<&mut ListState> {
        let seq = self.run.results.active()?.seq;
        self.lists.get_mut(&seq)
    }

    fn search_match(&self, row: usize) -> Option<bool> {
        self.find.matched(row)
    }

    fn open_row_menu(
        &mut self,
        row: usize,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(docs) = self.docs() else {
            return;
        };
        let Some(doc) = docs.get(row) else {
            return;
        };
        if let Some(state) = self.list_state_mut() {
            state.selected = Some(row);
        }
        let items = vec![copy_document_menu(&doc.body, cx), self.copy_all_menu(cx)];
        open_menu(window, at, items, cx);
        cx.notify();
    }
}

/// What a result shows instead of its rows: none at all, or none the search leaves.
pub(super) fn no_rows(count: usize, rows: &[usize], cx: &App) -> Option<AnyElement> {
    if count == 0 {
        let empty = empty_state(say(studio::COMMON_NO_ROWS_EMPTY, cx))
            .icon("table")
            .fill(true);
        return Some(empty.into_any_element());
    }
    if !rows.is_empty() {
        return None;
    }
    let empty = empty_state(say(studio::COMMON_NO_MATCHING_ROWS_EMPTY, cx))
        .icon("search")
        .fill(true);
    Some(mark("console-no-matching-rows", div().size_full().child(empty)).into_any_element())
}

pub(super) fn in_grid(body: AnyElement) -> AnyElement {
    mark("console-result-grid", div().size_full().child(body)).into_any_element()
}
