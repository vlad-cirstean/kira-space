//! Carries the selection over a reread of the same page. It names rows by number, and the records
//! under those numbers may have moved or gone.

use std::collections::{BTreeSet, HashMap};

use gpui::Context;
use kira_grid::Selection;

use super::DataView;

/// What makes a selected row the same row in the next read.
enum Held {
    Record(String),
    Insert(usize),
}

pub(super) struct Carried {
    selection: Selection,
    rows: HashMap<u64, Held>,
}

impl DataView {
    /// Taken before the new page replaces the old one.
    pub(super) fn hold_selection(&self, cx: &mut Context<Self>) -> Carried {
        let grid = self.grid.read(cx);
        let selection = grid.selection().clone();
        let mut rows = HashMap::new();
        // Whole columns name no record.
        if !matches!(selection, Selection::Columns { .. }) {
            for at in selection.rows(grid.source().row_count()) {
                let row = self.data_row(at);
                let held = match row.checked_sub(self.page_rows()) {
                    Some(insert) => Some(Held::Insert(insert)),
                    None => (self.rows.as_ref())
                        .and_then(|index| index.id_of(row))
                        .map(|id| Held::Record(id.to_owned())),
                };
                rows.extend(held.map(|held| (at, held)));
            }
        }
        Carried { selection, rows }
    }

    /// Selects the same records where they are now. A record that is gone, or has no key to know
    /// it by, is not selected.
    pub(super) fn restore_selection(&mut self, held: Carried, cx: &mut Context<Self>) {
        let moved = |at: u64| {
            let row = match held.rows.get(&at)? {
                Held::Record(id) => self.rows.as_ref()?.row_of(id)?,
                Held::Insert(insert) => {
                    (*insert < self.pending.inserts().len()).then(|| self.page_rows() + insert)?
                }
            };
            self.display_row(row).map(|at| at as u64)
        };
        let mut selection = held.selection.map_rows(moved);
        // A range must not take in a record that was outside it.
        if matches!(selection, Selection::Cells { .. }) {
            let count = self.grid.read(cx).source().row_count();
            let kept: BTreeSet<u64> = held.rows.keys().filter_map(|&at| moved(at)).collect();
            if selection.rows(count).into_iter().ne(kept) {
                selection = Selection::None;
            }
        }
        self.grid.update(cx, |grid, cx| grid.select(selection, cx));
    }
}
