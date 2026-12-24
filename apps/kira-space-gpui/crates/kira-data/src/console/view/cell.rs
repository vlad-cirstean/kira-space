//! The result cell the read-only cell editor shows.

use gpui::{Context, Window};
use kira_grid::Selection;

use super::ConsoleView;
use crate::celleditor::{PanelEvent, Selected};

impl ConsoleView {
    /// A click on a cell publishes it; rows and columns leave the last one shown.
    pub(super) fn selected_cell(&mut self, cx: &mut Context<Self>) {
        let Selection::Cells { anchor, head } = self.grid.read(cx).selection() else {
            return;
        };
        if anchor != head {
            return;
        }
        self.cell = self.cell_at(head.row, head.column);
        cx.notify();
    }

    fn cell_at(&self, row: u64, column: usize) -> Option<Selected> {
        let rows = self.shown.rows.as_ref()?;
        let page = rows.page();
        let at = usize::try_from(row).ok()?;
        let row = match &self.shown.filtered {
            Some(filtered) => *filtered.get(at)?,
            None => at,
        };
        let described = page.columns.get(column)?;
        let chunk = page.chunks.get(column)?;
        if row >= page.row_count {
            return None;
        }
        Some(Selected {
            connection_id: self.connection_id.clone(),
            path: self.path.clone(),
            row,
            column,
            name: described.name.clone(),
            data_type: described.data_type.clone(),
            type_class: described.type_class,
            value: (!chunk.is_null(row)).then(|| chunk.text(row).into_owned()),
            original: None,
            truncated: false,
            masked: false,
            has_primary_key: false,
            generated: false,
            pending_delete: false,
            stale: false,
            connection_read_only: false,
            writable: false,
        })
    }

    pub(super) fn on_panel(&mut self, event: &PanelEvent, _: &mut Window, cx: &mut Context<Self>) {
        if matches!(event, PanelEvent::Close) {
            self.cell = None;
            self.grid
                .update(cx, |grid, cx| grid.select(Selection::None, cx));
            cx.notify();
        }
    }
}
