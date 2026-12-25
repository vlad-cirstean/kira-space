//! A key-value result of the console: the key-value view's cells over one set of field rows.

use std::rc::Rc;

use gpui::prelude::*;
use gpui::{AnyElement, App, Context, div};
use gpui_component::ActiveTheme as _;
use kira_core::dialogs::context_menu::MenuItem;
use kira_studio::page::KeyValuePage;
use kira_ui::list::ListHandle;
use kira_ui::{mark, text};

use super::ConsoleView;
use super::documents::{in_grid, no_rows};
use crate::celleditor::Selected;
use crate::console::run::Body;
use crate::keyvalue::{cell, option_row, shown_text, value_column};
use crate::paged::{RowActs, RowStop, found, row_list};
use crate::result_grid;

const FIELD: f32 = 208.0;

#[derive(Default)]
pub(super) struct KvState {
    pub(super) list: ListHandle,
    /// A page row.
    pub(super) selected: Option<usize>,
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

    fn kv_row(&self, at: usize, stop: &RowStop, cx: &App) -> AnyElement {
        let Some(page) = self.keyvalue() else {
            return div().into_any_element();
        };
        let selected = self.kv_state().is_some_and(|s| s.selected == Some(at));
        let data = cx.theme().mono_font_family.clone();
        let field = cell(Some(FIELD)).font_family(data.clone());
        let field = found(field, self.find.matched_cell(at, 0))
            .child(text(shown_text(&page.fields.text(at))));
        let value = cell(None).font_family(data);
        let value = found(value, self.find.matched_cell(at, 1))
            .child(text(shown_text(&page.values.text(at))));
        let row = option_row(("console-result-kv-row", at), selected, stop)
            .child(field)
            .child(value);
        stop.mark(mark("console-result-kv-row", row))
            .data("row", at.to_string())
            .into_any_element()
    }

    fn kv_menu(
        &mut self,
        row: usize,
        _: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) -> Vec<MenuItem> {
        let Some(page) = self.keyvalue().cloned() else {
            return Vec::new();
        };
        let pair = move |row| {
            (
                page.fields.text(row).into_owned(),
                page.values.text(row).into_owned(),
            )
        };
        result_grid::entry_items(Rc::new(pair), self.kv_rows(), row, cx)
    }

    pub(super) fn keyvalue_result(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let count = self.keyvalue().map_or(0, |p| p.row_count);
        let rows = self.kv_rows();
        if let Some(body) = no_rows(count, &rows, cx) {
            return in_grid(body);
        }
        let Some(list) = self.kv_state().map(|s| s.list.clone()) else {
            return div().into_any_element();
        };
        let acts = RowActs {
            draw: |view: &Self, at, stop, _, cx| view.kv_row(at, stop, cx),
            select: Self::kv_select,
            menu: Self::kv_menu,
        };
        let body = row_list(
            "console-kv-rows",
            "console-result-kv-row",
            rows,
            &list,
            acts,
            cx,
        );
        in_grid(body)
    }
}
