//! `--bench`: the harness sampler over the grid's table.

use gpui::{App, Entity, Pixels, ScrollHandle, Window};
use harness::bench::Subject;

use crate::grid::{GridView, Table};

struct Grid(Entity<Table>);

impl Subject for Grid {
    fn rows(&self, cx: &App) -> usize {
        self.0.read(cx).delegate().source.row_count()
    }

    fn row_height(&self, cx: &App) -> Pixels {
        self.0.read(cx).delegate().row_height()
    }

    fn scroll(&self, cx: &App) -> ScrollHandle {
        self.0
            .read(cx)
            .vertical_scroll_handle
            .0
            .borrow()
            .base_handle
            .clone()
    }

    fn painted(&self, cx: &App) -> u64 {
        self.0.read(cx).delegate().painted()
    }
}

pub(crate) fn run(view: Entity<GridView>, window: &mut Window, cx: &mut App) {
    let table = view.read(cx).table().clone();
    harness::bench::run(Grid(table), window, cx);
}
