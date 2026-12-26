//! `kira-grid`'s `GridView` over a synthetic table.

use std::rc::Rc;

use anyhow::Context as _;
use gpui::{AppContext as _, Entity, IntoElement as _, ParentElement as _, Styled as _, div};
use kira_grid::{Cell, ColumnKind, GridColumn, GridView, RowSource};
use kira_ui::Density;

use crate::env::{self, Args};
use crate::sample;

pub(super) struct Synthetic {
    columns: Vec<GridColumn>,
    rows: u64,
}

impl Synthetic {
    pub(super) fn new(rows: u64, columns: usize) -> Self {
        let columns = (0..columns)
            .map(|at| GridColumn {
                key: format!("c{at}").into(),
                title: format!("column_{at}").into(),
                type_name: "text".into(),
                tip: Default::default(),
            })
            .collect();
        Self { columns, rows }
    }
}

impl RowSource for Synthetic {
    fn columns(&self) -> &[GridColumn] {
        &self.columns
    }

    fn row_count(&self) -> u64 {
        self.rows
    }

    fn cell(&self, row: u64, column: usize) -> Cell {
        let text = match column % 4 {
            0 => (row * 31 + column as u64).to_string(),
            1 => format!("customer {row} of column {column}"),
            2 => "2026-12-24 12:00:00".into(),
            _ => format!("r{row}c{column}"),
        };
        Cell {
            text: text.into(),
            ..Cell::default()
        }
    }

    fn kind(&self, column: usize) -> ColumnKind {
        match column % 4 {
            0 => ColumnKind::Number,
            2 => ColumnKind::Temporal,
            _ => ColumnKind::Text,
        }
    }
}

/// The grid fills the window, as it fills its tab.
struct Page(Entity<GridView>);

impl gpui::Render for Page {
    fn render(
        &mut self,
        _: &mut gpui::Window,
        _: &mut gpui::Context<Self>,
    ) -> impl gpui::IntoElement {
        div().size_full().child(self.0.clone()).into_any_element()
    }
}

pub(super) fn run(args: Args) {
    let rows = args.rows.unwrap_or(1_000_000);
    let columns = args.cols.unwrap_or(8);
    env::run(async move |mut cx| {
        let cx = &mut cx;
        let (tx, rx) = async_channel::bounded(1);
        let window = env::open_window(cx, move |_, cx| {
            let grid = cx.new(|_| GridView::new(Rc::new(Synthetic::new(rows, columns))));
            tx.try_send(grid.clone()).ok();
            cx.new(|_| Page(grid)).into()
        })
        .await?;
        let grid = rx.recv().await.context("the grid")?;
        sample::frames(window, cx, 5).await?;
        if args.idle {
            return sample::idle("grid", window, cx).await;
        }

        let height = f32::from(Density::Comfortable.row_height());
        let content = rows as f32 * height;
        sample::wheel(window, cx, 0.0, 10.0 * height)?;
        sample::frames(window, cx, 2).await?;
        let scrolled = cx.update(|cx| grid.read(cx).scroll_offset().0);
        assert!(scrolled > 0.0, "the wheel does not reach the grid");
        sample::wheel(window, cx, 0.0, -content)?;

        let case = format!("{rows} rows, {columns} columns, ");
        sample::scroll_motions("grid", &case, window, cx, content).await?;
        if columns > 20 {
            let case = format!("{case}200 px across per frame");
            sample::draws("grid", &case, window, cx, |cx, frame| {
                let back = if frame % 100 < 50 { 200.0 } else { -200.0 };
                sample::wheel(window, cx, back, 0.0)
            })
            .await?;
            let case = format!("{rows} rows, {columns} columns, diagonal");
            sample::draws("grid", &case, window, cx, |cx, frame| {
                let (dx, dy) = if frame % 100 < 50 {
                    (3.0, 120.0)
                } else {
                    (-3.0, -120.0)
                };
                sample::wheel(window, cx, dx, dy)
            })
            .await?;
        }
        let case = format!("{rows} rows, {columns} columns");
        sample::emit("grid", &case, "rss_mib", sample::rss_mib());
        Ok(())
    });
}
