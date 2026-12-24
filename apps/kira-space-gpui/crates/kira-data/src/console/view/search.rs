//! The grid of the shown result, and the console as a search host over it.

use std::rc::Rc;

use gpui::{Context, Entity};
use kira_grid::GridView;
use kira_i18n::messages::catalog::studio;
use kira_studio::page::TabularPage;
use kira_studio::pending::{Pending, RowIndex};

use super::ConsoleView;
use crate::find::{self, Find, FindHost};
use crate::grid::source::{Empty, Meta, PageSource, column_order};
use crate::view::say;

/// The result the grid draws.
#[derive(Default)]
pub(super) struct Shown {
    rows: Option<Rc<RowIndex>>,
    /// The page rows the search leaves, when it filters.
    filtered: Option<Rc<Vec<usize>>>,
}

impl ConsoleView {
    /// Points the grid at the result the strip shows.
    pub(super) fn show_active(&mut self, cx: &mut Context<Self>) {
        let page = self.run.results.active().and_then(|r| r.page.table());
        self.shown.rows = page.map(|page| Rc::new(RowIndex::new(Rc::new(page.clone()), None)));
        self.shown.filtered = None;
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

    fn find(&self) -> &Find {
        &self.find
    }

    fn find_mut(&mut self) -> &mut Find {
        &mut self.find
    }

    fn find_grid(&self) -> Entity<GridView> {
        self.grid.clone()
    }

    fn find_page(&self) -> Option<&TabularPage> {
        self.shown.rows.as_ref().map(|rows| &**rows.page())
    }

    fn find_position(&self, row: usize, column: usize) -> Option<(usize, usize)> {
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
