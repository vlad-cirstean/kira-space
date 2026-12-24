//! The grid of the shown result, and the console as a search host over it.

use std::rc::Rc;

use gpui::{Context, ScrollStrategy, Window};
use kira_i18n::messages::catalog::studio;
use kira_studio::document;
use kira_studio::pending::{Pending, RowIndex};
use kira_studio::search::Scan;

use super::ConsoleView;
use crate::console::run::{Body, ResultSet};
use crate::doc_list::{DocList as _, ListState};
use crate::find::{self, FindHost, find_fields};
use crate::grid::source::{Empty, Meta, PageSource, column_order};
use crate::view::say;

/// The result the grid draws.
#[derive(Default)]
pub(super) struct Shown {
    pub(super) rows: Option<Rc<RowIndex>>,
    /// The page rows the search leaves, when it filters.
    pub(super) filtered: Option<Rc<Vec<usize>>>,
}

fn items_hold(items: &[ResultSet<Body>], seq: u64) -> bool {
    items.iter().any(|r| r.seq == seq)
}

impl ConsoleView {
    /// Points the grid at the result the strip shows.
    pub(super) fn show_active(&mut self, cx: &mut Context<Self>) {
        self.lists
            .retain(|seq, _| items_hold(self.run.results.items(), *seq));
        if let Some(active) = self.run.results.active()
            && active.page.documents().is_some()
        {
            self.lists
                .entry(active.seq)
                .or_insert_with(|| ListState::new(false, cx));
        }
        self.kvs
            .retain(|seq, _| items_hold(self.run.results.items(), *seq));
        if let Some(active) = self.run.results.active()
            && matches!(active.page, Body::KeyValue(_))
        {
            self.kvs.entry(active.seq).or_default();
        }
        let page = self.run.results.active().and_then(|r| r.page.table());
        self.shown.rows = page.map(|page| Rc::new(RowIndex::new(page.clone(), None)));
        self.shown.filtered = None;
        self.cell = None;
        find::rescan(self, cx);
        self.draw(true, cx);
        cx.notify();
    }

    /// `fresh` starts the grid over, dropping its selection; otherwise only the marks changed.
    fn draw(&mut self, fresh: bool, cx: &mut Context<Self>) {
        let Some(rows) = self.shown.rows.clone() else {
            self.grid
                .update(cx, |grid, cx| grid.set_source(Rc::new(Empty), cx));
            return;
        };
        let order = column_order(rows.page(), &[]);
        let meta = Meta {
            shown: self.shown.filtered.clone(),
            scan: self.find.scan.clone(),
            current: find::current_match(self),
            unsorted: true,
            ..Meta::default()
        };
        let empty = say(studio::COMMON_NO_MATCHING_ROWS_EMPTY, cx);
        let source = Rc::new(PageSource::new(
            rows,
            order,
            Pending::default(),
            meta,
            empty,
        ));
        self.grid.update(cx, |grid, cx| {
            if fresh {
                grid.set_source(source, cx);
            } else {
                grid.replace_source(source, cx);
            }
        });
    }
}

impl FindHost for ConsoleView {
    const PREFIX: &'static str = "console-";

    find_fields!();

    fn find_rows(&self) -> Option<usize> {
        match &self.run.results.active()?.page {
            Body::Documents(documents) => Some(documents.docs.len()),
            Body::KeyValue(page) => Some(page.row_count),
            _ => self.shown.rows.as_ref().map(|rows| rows.page().row_count),
        }
    }

    fn find_step(&self, scan: &mut Scan) {
        match self.run.results.active().map(|r| &r.page) {
            // A document is searched as its one preview line.
            Some(Body::Documents(documents)) => {
                let docs = &documents.docs;
                scan.step(docs.len(), 1, |row, _| {
                    Some(document::preview_line(&docs.get(row)?.body))
                });
            }
            Some(Body::KeyValue(page)) => {
                scan.step(page.row_count, 2, |row, column| {
                    let chunk = if column == 0 {
                        &page.fields
                    } else {
                        &page.values
                    };
                    Some(chunk.text(row).into_owned())
                });
            }
            _ => {
                if let Some(rows) = &self.shown.rows {
                    find::step_table(scan, rows.page(), None);
                }
            }
        }
    }

    fn find_reveal(&mut self, row: usize, column: usize, cx: &mut Context<Self>) {
        if let Some(state) = self.kv_state() {
            state.list.reveal(row.to_string());
            return cx.notify();
        }
        if self.docs().is_none() {
            return find::reveal_cell(&self.grid, row, column, cx);
        }
        let at = self.document_rows().iter().position(|&r| r == row);
        if let (Some(at), Some(state)) = (at, self.list_state()) {
            state.scroll.scroll_to_item(at, ScrollStrategy::Nearest);
            cx.notify();
        }
    }

    fn find_focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(list) = self.kv_state().map(|s| &s.list) {
            let row = list.active().unwrap_or_else(|| "0".into());
            list.focus(row);
            return cx.notify();
        }
        match self.list_state().filter(|_| self.docs().is_some()) {
            Some(state) => state.focus.clone().focus(window, cx),
            None => self.grid.update(cx, |grid, cx| grid.focus(window, cx)),
        }
    }

    fn find_position(&self, row: usize, column: usize) -> Option<(usize, usize)> {
        if self.docs().is_some() || self.kv_state().is_some() {
            return Some((row, column));
        }
        let row = match &self.shown.filtered {
            Some(shown) => shown.iter().position(|&r| r == row)?,
            None => row,
        };
        Some((row, column))
    }

    // A changed filter moves records, so the selection goes rather than lands on another row.
    fn find_redraw(&mut self, _keep: bool, cx: &mut Context<Self>) {
        let next = self.find.filtered().map(Rc::new);
        let moved = next != self.shown.filtered;
        self.shown.filtered = next;
        self.draw(moved, cx);
        cx.notify();
    }
}
