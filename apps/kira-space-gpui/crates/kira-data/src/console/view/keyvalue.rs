//! A key-value result of the console: the key-value view's cells over one set of field rows.

use kira_ui::scale::CONSOLE_FIELD_W;
use kira_ui::table::{Cell, ColumnWidth, list_table, table_column};
use std::rc::Rc;

use gpui::prelude::*;
use gpui::{AnyElement, Context, Role, div, px};
use kira_core::dialogs::context_menu::MenuItem;
use kira_studio::page::KeyValuePage;
use kira_ui::list::ListHandle;
use kira_ui::mark;
use kira_ui::tokens::colours;

use super::ConsoleView;
use super::documents::{in_grid, no_rows};
use crate::celleditor::Selected;
use crate::console::run::Body;
use crate::keyvalue::{shown_text, value_column};
use crate::paged::{RowActs, RowStop, found, row_list};
use crate::result_grid;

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

    fn kv_row(&self, at: usize, stop: &RowStop) -> AnyElement {
        let Some(page) = self.keyvalue() else {
            return div().into_any_element();
        };
        let selected = self.kv_state().is_some_and(|s| s.selected == Some(at));
        let ink = if selected {
            colours::FG
        } else {
            colours::FG_MUTED
        };
        let mut field = Cell::data(shown_text(&page.fields.text(at))).ink(ink);
        // The web fills the picked field alone, not the row.
        if selected {
            field = field.ground(colours::SELECT.hsla());
        }
        let value = Cell::data(shown_text(&page.values.text(at)));
        let cells = [
            found(field, self.find.matched_cell(at, 0)),
            found(value, self.find.matched_cell(at, 1)),
        ];
        let columns = [
            table_column("").width(ColumnWidth::Fixed(px(CONSOLE_FIELD_W))),
            table_column(""),
        ];
        let row = list_table(columns)
            .line(("console-result-kv-row", at), cells, false)
            .role(Role::ListBoxOption)
            .aria_selected(selected)
            .track_focus(&stop.focus);
        stop.mark(mark("console-result-kv-row", row))
            .data("row", at.to_string())
            .selected(selected)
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
            draw: |view: &Self, at, stop, _, _| view.kv_row(at, stop),
            select: Self::kv_select,
            moved: Self::kv_select,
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
