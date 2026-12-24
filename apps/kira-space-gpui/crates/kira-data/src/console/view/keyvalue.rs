//! A key-value result of the console: the key-value view's cells over one set of field rows.

use std::rc::Rc;

use gpui::prelude::*;
use gpui::{AnyElement, App, Context, Role, div};
use kira_core::dialogs::context_menu::MenuItem;
use kira_i18n::messages::catalog::{common, studio};
use kira_studio::beautify;
use kira_studio::page::KeyValuePage;
use kira_ui::controls::empty_state;
use kira_ui::list::ListHandle;
use kira_ui::tokens::colours;
use kira_ui::{mark, text};
use serde_json::{Value, json};

use super::ConsoleView;
use crate::celleditor::Selected;
use crate::console::run::Body;
use crate::keyvalue::{cell, shown_text, value_column};
use crate::paged::{RowActs, RowStop, found, row_list};
use crate::view::{copy_item, say};

const FIELD: f32 = 208.0;

#[derive(Default)]
pub(super) struct KvState {
    pub(super) list: ListHandle,
    /// A page row.
    pub(super) selected: Option<usize>,
}

fn entry_json(page: &KeyValuePage, row: usize) -> String {
    let mut entry = serde_json::Map::new();
    entry.insert(
        page.fields.text(row).into_owned(),
        Value::from(page.values.text(row).into_owned()),
    );
    beautify::pretty_json(&json!(entry).to_string())
}

impl ConsoleView {
    fn keyvalue(&self) -> Option<&Rc<KeyValuePage>> {
        match &self.run.results.active()?.page {
            Body::KeyValue(page) => Some(page),
            _ => None,
        }
    }

    pub(super) fn kv_state(&self) -> Option<&KvState> {
        self.kvs.get(&self.run.results.active()?.seq)
    }

    /// The page rows drawn: all of them, or what the search leaves.
    fn kv_rows(&self) -> Vec<usize> {
        self.find.drawn(self.keyvalue().map_or(0, |p| p.row_count))
    }

    fn kv_select(&mut self, row: usize, cx: &mut Context<Self>) {
        let Some(page) = self.keyvalue().cloned() else {
            return;
        };
        let Some(seq) = self.run.results.active().map(|r| r.seq) else {
            return;
        };
        if let Some(state) = self.kvs.get_mut(&seq) {
            state.selected = Some(row);
        }
        let field = page.fields.text(row).into_owned();
        let name = if field.is_empty() {
            "value".to_owned()
        } else {
            field
        };
        self.cell = Some(Selected::of(
            &self.connection_id,
            &self.path,
            &page,
            (row, 0),
            &value_column(name, "text".to_owned()),
            Some(page.values.text(row).into_owned()),
        ));
        cx.notify();
    }

    fn kv_row(&self, at: usize, stop: &RowStop) -> AnyElement {
        let Some(page) = self.keyvalue() else {
            return div().into_any_element();
        };
        let selected = self.kv_state().is_some_and(|s| s.selected == Some(at));
        let field = cell(Some(FIELD)).text_color(colours::FG_MUTED.hsla());
        let field = found(field, self.find.matched_cell(at, 0))
            .child(text(shown_text(&page.fields.text(at))));
        let value = found(cell(None), self.find.matched_cell(at, 1))
            .child(text(shown_text(&page.values.text(at))));
        let row = div()
            .id(("console-result-kv-row", at))
            .role(Role::ListBoxOption)
            .aria_selected(selected)
            .track_focus(&stop.focus)
            .flex()
            .size_full()
            .when(selected, |el| el.bg(colours::SELECT.hsla()))
            .child(field)
            .child(value);
        stop.mark(mark("console-result-kv-row", row))
            .data("row", at.to_string())
            .into_any_element()
    }

    fn kv_menu(&self, row: usize, cx: &App) -> Vec<MenuItem> {
        let Some(page) = self.keyvalue().cloned() else {
            return Vec::new();
        };
        let rows = self.kv_rows();
        let one = {
            let page = page.clone();
            copy_item(
                "copy-as-json",
                common::ACTION_COPY_AS_JSON_LABEL,
                common::COPY_COPIED_JSON_ANNOUNCE,
                move || entry_json(&page, row),
                cx,
            )
        };
        let all = copy_item(
            "copy-all-as-json",
            studio::COPY_ALL_AS_JSON_LABEL,
            studio::COPY_ALL_AS_JSON_ANNOUNCE,
            move || {
                let entries: Vec<String> = rows.iter().map(|&row| entry_json(&page, row)).collect();
                format!("[{}]", entries.join(",\n"))
            },
            cx,
        );
        vec![one, all]
    }

    pub(super) fn keyvalue_result(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let count = self.keyvalue().map_or(0, |p| p.row_count);
        let rows = self.kv_rows();
        let body = if count == 0 {
            empty_state(say(studio::COMMON_NO_ROWS_EMPTY, cx))
                .icon("table")
                .fill(true)
                .into_any_element()
        } else if rows.is_empty() {
            let empty = empty_state(say(studio::COMMON_NO_MATCHING_ROWS_EMPTY, cx))
                .icon("search")
                .fill(true);
            mark("console-no-matching-rows", div().size_full().child(empty)).into_any_element()
        } else {
            let Some(list) = self.kv_state().map(|s| s.list.clone()) else {
                return div().into_any_element();
            };
            let acts = RowActs {
                draw: |view: &Self, at, stop, _, _| view.kv_row(at, stop),
                select: Self::kv_select,
                menu: Self::kv_menu,
            };
            row_list(
                "console-kv-rows",
                "console-result-kv-row",
                rows,
                &list,
                acts,
                cx,
            )
        };
        mark("console-result-grid", div().size_full().child(body)).into_any_element()
    }
}
