//! A selection drag: past the body's edge it scrolls on a timer and keeps extending.

use std::time::Duration;

use gpui::{Context, Pixels, Point, Task};

use crate::selection::{Pos, Selection};
use crate::view::{GUTTER, GridView, row_height};

const TICK: Duration = Duration::from_millis(50);
/// Rows one tick may move: the further past the edge, the faster.
const MAX_STEP: u64 = 10;

/// The left button is down on a cell or the gutter.
pub(crate) struct Selecting {
    pointer: Point<Pixels>,
    scroll: Option<Task<()>>,
}

impl GridView {
    pub(crate) fn start_selecting(&mut self, pointer: Point<Pixels>, cx: &mut Context<Self>) {
        self.selecting = Some(Selecting {
            pointer,
            scroll: None,
        });
        // The next paint follows the pointer over the window.
        cx.notify();
    }

    pub(crate) fn drag_selection(&mut self, pointer: Point<Pixels>, cx: &mut Context<Self>) {
        let outside = self.past_edge(pointer) != (0.0, 0.0);
        let Some(selecting) = &mut self.selecting else {
            return;
        };
        selecting.pointer = pointer;
        if !outside {
            selecting.scroll = None;
        } else if selecting.scroll.is_none() {
            selecting.scroll = Some(cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(TICK).await;
                    if this.update(cx, |grid, cx| grid.auto_scroll(cx)).is_err() {
                        return;
                    }
                }
            }));
        }
    }

    /// How far `pointer` is left or right and above or below the body's cells.
    fn past_edge(&self, pointer: Point<Pixels>) -> (f64, f64) {
        let (x, y) = self.in_body(pointer);
        let past = |at: f64, from: f64, to: f64| (at - from).min(0.0) + (at - to).max(0.0);
        (past(x, GUTTER, self.size.0), past(y, 0.0, self.size.1))
    }

    fn in_body(&self, pointer: Point<Pixels>) -> (f64, f64) {
        (
            f64::from(f32::from(pointer.x)) - self.origin.0,
            f64::from(f32::from(pointer.y)) - self.origin.1,
        )
    }

    fn auto_scroll(&mut self, cx: &mut Context<Self>) {
        let Some(pointer) = self.selecting.as_ref().map(|s| s.pointer) else {
            return;
        };
        let rows = self.source.row_count();
        let columns = self.source.columns().len();
        let (dx, dy) = self.past_edge(pointer);
        let Some(head) = self.selection.head() else {
            return;
        };
        if rows == 0 || columns == 0 || (dx, dy) == (0.0, 0.0) {
            return;
        }
        let height = row_height();
        let visible = self.top.visible(rows, height, self.size.1);
        let step = ((dy.abs() / height) as u64 + 1).min(MAX_STEP);
        let (x, y) = self.in_body(pointer);
        let row = if dy < 0.0 {
            visible.start.saturating_sub(step)
        } else if dy > 0.0 {
            (visible.end.saturating_sub(1) + step).min(rows - 1)
        } else {
            (self.top.row + ((y + self.top.offset) / height) as u64).min(rows - 1)
        };
        match &self.selection {
            Selection::Rows {
                rows: marked,
                anchor,
            } => {
                // The gutter drag has no head: its far end follows the pointer.
                let far = match marked.first() {
                    Some(&first) if first < *anchor => first,
                    _ => marked.last().copied().unwrap_or(*anchor),
                };
                let row = if dy == 0.0 { far } else { row };
                let next = self.selection.click_row(row, true, false);
                self.select(next, cx);
                self.reveal(
                    Pos {
                        row,
                        column: self.first_shown(),
                    },
                    cx,
                );
            }
            _ => {
                let column = if dx < 0.0 {
                    head.column.saturating_sub(1)
                } else if dx > 0.0 {
                    (head.column + 1).min(columns - 1)
                } else {
                    self.column_at(x - GUTTER + self.left)
                };
                let to = Pos { row, column };
                let next = self.selection.move_to(to, true);
                self.select(next, cx);
                self.reveal(to, cx);
            }
        }
    }

    /// The column over `x` pixels of content.
    fn column_at(&self, x: f64) -> usize {
        let mut end = 0.0;
        let found = self.widths.iter().position(|width| {
            end += width;
            x < end
        });
        found.unwrap_or_else(|| self.widths.len().saturating_sub(1))
    }

    fn first_shown(&self) -> usize {
        self.column_at(self.left)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell as Flag;
    use std::rc::Rc;

    use gpui::{
        AppContext as _, Entity, IntoElement, Modifiers, MouseButton, ParentElement as _, Render,
        Styled as _, TestAppContext, VisualTestContext, Window, div, point, px,
    };

    use super::*;
    use crate::{Cell, GridColumn, GridEvent, RowSource};

    struct Long(Vec<GridColumn>);

    impl RowSource for Long {
        fn columns(&self) -> &[GridColumn] {
            &self.0
        }

        fn row_count(&self) -> u64 {
            1000
        }

        fn cell(&self, _: u64, _: usize) -> Cell {
            Cell::default()
        }
    }

    /// A grid smaller than its window, so the pointer can leave it.
    struct Host(Entity<GridView>);

    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().w(px(400.0)).h(px(200.0)).child(self.0.clone())
        }
    }

    fn open(cx: &mut TestAppContext) -> (Entity<GridView>, &mut VisualTestContext) {
        let columns = ["a", "b"].map(|name| GridColumn {
            key: name.into(),
            title: name.into(),
            type_name: "int4".into(),
            tip: Default::default(),
        });
        let grid = cx.new(|_| GridView::new(Rc::new(Long(columns.to_vec()))));
        let held = grid.clone();
        let (_, cx) = cx.add_window_view(|_, _| Host(held));
        // A second frame: the header is hit tested against the measured body.
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        (grid, cx)
    }

    #[gpui::test]
    fn a_drag_past_the_edge_scrolls_and_selects(cx: &mut TestAppContext) {
        let (grid, cx) = open(cx);
        let (origin, height) = grid.read_with(cx, |grid, _| (grid.origin, grid.size.1));
        let x = px((origin.0 + GUTTER + 10.0) as f32);
        let none = Modifiers::default();
        cx.simulate_mouse_down(point(x, px(origin.1 as f32 + 5.0)), MouseButton::Left, none);
        cx.run_until_parked();
        let below = point(x, px((origin.1 + height + 100.0) as f32));
        cx.simulate_mouse_move(below, MouseButton::Left, none);
        for _ in 0..20 {
            cx.executor().advance_clock(TICK);
            cx.run_until_parked();
        }
        let selected = |cx: &mut VisualTestContext| {
            grid.read_with(cx, |grid, _| grid.selection.rows(1000).len())
        };
        let reached = selected(cx);
        assert!(reached as f64 > height / row_height() + 20.0, "{reached}");

        cx.simulate_mouse_up(below, MouseButton::Left, none);
        cx.executor().advance_clock(TICK * 4);
        cx.run_until_parked();
        assert_eq!(selected(cx), reached, "the release ends the scroll");
    }

    #[gpui::test]
    fn a_resize_released_outside_the_grid_is_reported(cx: &mut TestAppContext) {
        let (grid, cx) = open(cx);
        let resized = Rc::new(Flag::new(false));
        let seen = resized.clone();
        let _watch = cx.update(|_, cx| {
            cx.subscribe(&grid, move |_, event, _| {
                if *event == GridEvent::Resized {
                    seen.set(true);
                }
            })
        });
        let (origin, width) = grid.read_with(cx, |grid, _| (grid.origin, grid.widths[0]));
        let edge = point(
            px((origin.0 + GUTTER + width - 2.0) as f32),
            px(origin.1 as f32 - 10.0),
        );
        let outside = point(edge.x + px(60.0), px(500.0));
        let none = Modifiers::default();
        cx.simulate_mouse_move(edge, None, none);
        cx.run_until_parked();
        cx.simulate_mouse_down(edge, MouseButton::Left, none);
        cx.run_until_parked();
        cx.simulate_mouse_move(outside, MouseButton::Left, none);
        cx.simulate_mouse_up(outside, MouseButton::Left, none);
        cx.run_until_parked();
        assert!(resized.get());
        grid.read_with(cx, |grid, _| assert_eq!(grid.widths[0], width + 60.0));
    }
}
