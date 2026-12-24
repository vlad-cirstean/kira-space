//! What the grid gives the cell editor, and what it does with the panel's answers.

use gpui::{App, Context, Window};
use kira_grid::Selection;
use kira_studio::Connections;

use super::DataView;
use crate::celleditor::{PanelEvent, Selected};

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
        Some(Selected {
            connection_id: self.connection_id.clone(),
            path: self.path.clone(),
            row,
            column,
            name: described.name.clone(),
            data_type: described.data_type.clone(),
            type_class: described.type_class,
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
        })
    }

    pub(super) fn on_panel(&mut self, event: &PanelEvent, _: &mut Window, cx: &mut Context<Self>) {
        match event {
            PanelEvent::Stage { row, column, value } => {
                if self.can_edit(cx) {
                    self.stage(*row, *column, Some(value.clone()), cx);
                }
            }
            PanelEvent::Revert { row, column } => {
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
