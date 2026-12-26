//! What the grid gives the cell editor, and what it does with the panel's answers.

use gpui::{App, Context, Window};
use kira_grid::Selection;
use kira_i18n::messages::catalog::studio;
use kira_studio::Connections;

use super::DataView;
use crate::celleditor::{PageStamp, PanelEvent, Selected};
use crate::paged::PageHost as _;
use crate::view::say;

impl DataView {
    /// The one selected cell, `None` for a range, rows or columns.
    pub(super) fn selected_cell(&self, cx: &mut App) -> Option<Selected> {
        let Selection::Cells { anchor, head } = self.grid.read(cx).selection() else {
            return None;
        };
        if anchor != head {
            return None;
        }
        let column = head.column;
        let row = self.data_row(head.row);
        let (rows, source) = self.source_column(column)?;
        let page = rows.page();
        let described = page.columns.get(source)?;
        let existing = row < page.row_count;
        if !existing && row >= page.row_count + self.pending.inserts().len() {
            return None;
        }
        let value = self.value_of(row, source);
        let masked = value.as_deref().and_then(|value| {
            let masks = self.privacy.masks.as_ref()?;
            masks.apply(&described.name, value)
        });
        let original = self
            .pending
            .original(&rows, row, &described.name)
            .cloned()
            .filter(|_| masked.is_none());
        let truncated = existing && page.chunks.get(source).is_some_and(|c| c.is_truncated(row));
        let writable = self.can_edit(cx);
        let stale = self.stale(cx);
        let record = Connections::shared(cx);
        let connection_read_only = record
            .read(cx)
            .record(&self.connection_id)
            .is_some_and(|r| r.read_only);
        let base = Selected::of(
            &self.connection_id,
            &self.path,
            rows.page(),
            (row, column),
            described,
            None,
        );
        Some(Selected {
            masked: masked.is_some(),
            value: masked.or(value),
            original,
            truncated,
            has_primary_key: rows.has_primary_key(),
            generated: described.generated,
            pending_delete: self.pending.is_deleted(&rows, row),
            stale,
            connection_read_only,
            writable,
            ..base
        })
    }

    /// Whether the cell's page is still the loaded one; says so when it is not.
    fn loaded(&mut self, page: &PageStamp, cx: &mut Context<Self>) -> bool {
        let same = self.rows.as_ref().is_some_and(|rows| page.is(rows.page()));
        if !same {
            self.edit.error = Some(say(studio::GRID_EDIT_NOT_STAGED_ERROR, cx).to_string());
            cx.notify();
        }
        same
    }

    pub(super) fn on_panel(&mut self, event: &PanelEvent, _: &mut Window, cx: &mut Context<Self>) {
        match event {
            PanelEvent::Stage {
                page,
                row,
                column,
                value,
            } => {
                if !self.loaded(page, cx) {
                    return;
                }
                if self.can_edit(cx) {
                    self.stage(*row, *column, Some(value.clone()), cx);
                }
            }
            PanelEvent::Revert { page, row, column } => {
                if !self.loaded(page, cx) {
                    return;
                }
                let original = self.source_column(*column).and_then(|(rows, source)| {
                    let name = &rows.page().columns.get(source)?.name;
                    self.pending.original(&rows, *row, name).cloned()
                });
                if let Some(original) = original {
                    self.stage(*row, *column, original, cx);
                }
            }
            PanelEvent::Close => {
                self.grid
                    .update(cx, |grid, cx| grid.select(Selection::None, cx));
                cx.notify();
            }
        }
    }
}
