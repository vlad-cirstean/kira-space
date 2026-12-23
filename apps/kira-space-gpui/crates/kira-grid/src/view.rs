//! The grid view: only the rows and columns in the viewport become elements.

use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;

use gpui::{
    AnyElement, ClipboardItem, Context, EventEmitter, FocusHandle, Focusable,
    InteractiveElement as _, IntoElement, KeyDownEvent, Modifiers, MouseButton, MouseDownEvent,
    MouseMoveEvent, ParentElement as _, Pixels, Render, ScrollEvent, SharedString, Styled as _,
    Window, canvas, div, px,
};
use kira_ui::tokens::{colours, lengths};
use kira_ui::{Density, KiraStyle as _, TextSize, Truncate, mark, text};

use crate::clipboard::columns_to_tsv;
use crate::layout::{self, MIN_WIDTH, ScrollTop};
use crate::selection::{Pos, Selection};
use crate::{ColumnKind, GridEvent, RowSource};

const GUTTER: f64 = 56.0;
/// Advance of one mono character per point of font size.
const ADVANCE: f64 = 0.6;
/// How much of a cell measures its column.
const MEASURE_CHARS: usize = 512;
/// Characters a cell draws: the rest is beyond any column width.
const DRAWN_CHARS: usize = 2000;
const RESIZE_HANDLE: f32 = 6.0;

/// A column drag in progress.
#[derive(Clone, Copy)]
struct Resize {
    column: usize,
    from: Pixels,
    width: f64,
}

/// The grid over one row source.
pub struct GridView {
    source: Rc<dyn RowSource>,
    widths: Vec<f64>,
    /// Widths the user dragged, by column key: they outlive a reload.
    dragged: HashMap<SharedString, f64>,
    top: ScrollTop,
    left: f64,
    /// Of the body, as last painted.
    size: (f64, f64),
    selection: Selection,
    resize: Option<Resize>,
    /// The row count [`GridEvent::NearEnd`] was last sent for.
    ended_at: Option<u64>,
    focus: Option<FocusHandle>,
}

impl EventEmitter<GridEvent> for GridView {}

fn row_height() -> f64 {
    f64::from(f32::from(Density::Comfortable.row_height()))
}

/// One drawn line: line breaks would grow the row.
fn drawn(value: &str) -> SharedString {
    let mut out: String = value
        .chars()
        .take(DRAWN_CHARS)
        .map(|c| if c == '\n' || c == '\r' { ' ' } else { c })
        .collect();
    if value.chars().nth(DRAWN_CHARS).is_some() {
        out.push('…');
    }
    out.into()
}

fn measured(source: &dyn RowSource) -> Vec<f64> {
    let advance = ADVANCE * f64::from(lengths::T_MD);
    let wide = |chars: usize| chars as f64 * advance;
    source
        .columns()
        .iter()
        .enumerate()
        .map(|(column, header)| {
            let cells = (0..source.row_count().min(layout::SAMPLE_ROWS)).map(|row| {
                let cell = source.cell(row, column);
                wide(cell.text.chars().take(MEASURE_CHARS).count())
            });
            layout::initial_width(wide(header.title.chars().count()), cells)
        })
        .collect()
}

impl GridView {
    pub fn new(source: Rc<dyn RowSource>) -> Self {
        let widths = measured(source.as_ref());
        Self {
            source,
            widths,
            dragged: HashMap::new(),
            top: ScrollTop::default(),
            left: 0.0,
            size: (0.0, 0.0),
            selection: Selection::None,
            resize: None,
            ended_at: None,
            focus: None,
        }
    }

    pub fn source(&self) -> &Rc<dyn RowSource> {
        &self.source
    }

    /// Shows another page from its top; the horizontal position and dragged widths stay.
    pub fn set_source(&mut self, source: Rc<dyn RowSource>, cx: &mut Context<Self>) {
        self.widths = measured(source.as_ref());
        for (width, column) in self.widths.iter_mut().zip(source.columns()) {
            if let Some(dragged) = self.dragged.get(&column.key) {
                *width = *dragged;
            }
        }
        self.source = source;
        self.top = ScrollTop::default();
        self.selection = Selection::None;
        self.ended_at = None;
        cx.notify();
    }

    pub fn selection(&self) -> &Selection {
        &self.selection
    }

    pub fn select(&mut self, selection: Selection, cx: &mut Context<Self>) {
        if selection == self.selection {
            return;
        }
        self.selection = selection;
        let columns = self.source.columns().len();
        let rows = self.selection.rows(self.source.row_count());
        let spanned = self.selection.columns(columns);
        if let (Some(&first), Some(&last), Some(&left), Some(&right)) =
            (rows.first(), rows.last(), spanned.first(), spanned.last())
        {
            let (anchor, head) = match self.selection {
                Selection::Cells { anchor, head } => {
                    ((anchor.row, anchor.column), (head.row, head.column))
                }
                _ => ((first, left), (last, right)),
            };
            cx.emit(GridEvent::Selection { anchor, head });
        }
        cx.notify();
    }

    fn total_width(&self) -> f64 {
        self.widths.iter().sum()
    }

    /// The width cells have beside the gutter.
    fn body_width(&self) -> f64 {
        (self.size.0 - GUTTER).max(0.0)
    }

    fn scroll_by(&mut self, dx: f64, dy: f64, cx: &mut Context<Self>) {
        let rows = self.source.row_count();
        self.top = self.top.scrolled(dy, rows, row_height(), self.size.1);
        let end = (self.total_width() - self.body_width()).max(0.0);
        self.left = (self.left + dx).clamp(0.0, end);
        cx.notify();
    }

    fn reveal(&mut self, at: Pos, cx: &mut Context<Self>) {
        let rows = self.source.row_count();
        self.top = self.top.revealing(at.row, rows, row_height(), self.size.1);
        self.left = layout::reveal_column(&self.widths, at.column, self.left, self.body_width());
        cx.notify();
    }

    /// The selection as tab-separated text of what the grid shows.
    pub fn selection_tsv(&self) -> Option<String> {
        if self.selection.is_empty() {
            return None;
        }
        let rows = self.selection.rows(self.source.row_count());
        let columns = self.selection.columns(self.source.columns().len());
        Some(columns_to_tsv(rows, &columns, |row, column| {
            let cell = self.source.cell(row, column);
            (!cell.null).then(|| cell.text.to_string())
        }))
    }

    fn copy(&self, cx: &mut Context<Self>) {
        if let Some(tsv) = self.selection_tsv() {
            cx.write_to_clipboard(ClipboardItem::new_string(tsv));
        }
    }

    fn key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let Modifiers {
            shift,
            platform,
            control,
            ..
        } = event.keystroke.modifiers;
        let command = platform || control;
        let rows = self.source.row_count();
        let columns = self.source.columns().len();
        if rows == 0 || columns == 0 {
            return false;
        }
        let key = event.keystroke.key.as_str();
        match key {
            "c" if command => {
                self.copy(cx);
                return true;
            }
            "a" if command => {
                let end = Pos {
                    row: rows - 1,
                    column: columns - 1,
                };
                let all = Selection::Cells {
                    anchor: Pos::default(),
                    head: end,
                };
                self.select(all, cx);
                return true;
            }
            "escape" => {
                self.select(Selection::None, cx);
                return true;
            }
            "enter" => {
                if let Some(at) = self.selection.head() {
                    cx.emit(GridEvent::Activate {
                        row: at.row,
                        column: at.column,
                    });
                }
                return true;
            }
            _ => {}
        }
        let page = ((self.size.1 / row_height()).floor() as u64).max(1);
        let Some(from) = self.selection.head() else {
            if matches!(key, "up" | "down" | "left" | "right") {
                self.select(Selection::cell(Pos::default()), cx);
                return true;
            }
            return false;
        };
        let mut to = from;
        match key {
            "up" if command => to.row = 0,
            "down" if command => to.row = rows - 1,
            "up" => to.row = from.row.saturating_sub(1),
            "down" => to.row = (from.row + 1).min(rows - 1),
            "left" if command => to.column = 0,
            "right" if command => to.column = columns - 1,
            "left" => to.column = from.column.saturating_sub(1),
            "right" => to.column = (from.column + 1).min(columns - 1),
            "pageup" => to.row = from.row.saturating_sub(page),
            "pagedown" => to.row = (from.row + page).min(rows - 1),
            "home" => {
                to.column = 0;
                if command {
                    to.row = 0;
                }
            }
            "end" => {
                to.column = columns - 1;
                if command {
                    to.row = rows - 1;
                }
            }
            _ => return false,
        }
        let next = self.selection.move_to(to, shift);
        self.select(next, cx);
        self.reveal(to, cx);
        true
    }

    fn press_cell(&mut self, at: Pos, event: &MouseDownEvent, cx: &mut Context<Self>) {
        match event.button {
            MouseButton::Right => {
                if !self.selection.contains(at) {
                    self.select(Selection::cell(at), cx);
                }
                cx.emit(GridEvent::Menu {
                    row: at.row,
                    column: at.column,
                    at: event.position,
                });
            }
            _ => {
                let next = self.selection.move_to(at, event.modifiers.shift);
                self.select(next, cx);
                if event.click_count == 2 {
                    cx.emit(GridEvent::Activate {
                        row: at.row,
                        column: at.column,
                    });
                }
            }
        }
    }

    fn moved(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let Some(resize) = self.resize else {
            return;
        };
        if event.pressed_button != Some(MouseButton::Left) {
            self.resize = None;
            return;
        }
        let delta = f64::from(f32::from(event.position.x - resize.from));
        let width = (resize.width + delta).max(MIN_WIDTH);
        if let (Some(slot), Some(column)) = (
            self.widths.get_mut(resize.column),
            self.source.columns().get(resize.column),
        ) {
            *slot = width;
            self.dragged.insert(column.key.clone(), width);
            cx.notify();
        }
    }

    fn header(&self, shown: &Range<usize>, start: f64, cx: &mut Context<Self>) -> impl IntoElement {
        let height = row_height() as f32;
        let mut x = GUTTER + start - self.left;
        let mut cells = Vec::with_capacity(shown.len());
        for column in shown.clone() {
            let meta = &self.source.columns()[column];
            let width = self.widths[column];
            let handle = div()
                .id(("resize", column))
                .absolute()
                .top_0()
                .right_0()
                .h_full()
                .w(px(RESIZE_HANDLE))
                .cursor_col_resize()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |grid, event: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        grid.resize = Some(Resize {
                            column,
                            from: event.position.x,
                            width: grid.widths[column],
                        });
                    }),
                );
            let cell = div()
                .id(("header", column))
                .absolute()
                .top_0()
                .left(px(x as f32))
                .w(px(width as f32))
                .h(px(height))
                .flex()
                .items_center()
                .px(px(lengths::S_4))
                .border_r_1()
                .border_color(colours::GRID_LINE)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |grid, event: &MouseDownEvent, window, cx| {
                        grid.take_focus(window, cx);
                        let next = grid.selection.click_column(
                            column,
                            event.modifiers.shift,
                            event.modifiers.platform || event.modifiers.control,
                        );
                        grid.select(next, cx);
                    }),
                )
                .child(
                    div()
                        .truncated(Truncate::End)
                        .child(mark("grid-column-name", text(meta.title.clone()))),
                )
                .child(mark("grid-resize-handle", handle));
            cells.push(mark("grid-header-column", cell).data("column", meta.key.clone()));
            x += width;
        }
        div()
            .relative()
            .w_full()
            .h(px(height))
            .flex_none()
            .overflow_hidden()
            .bg(colours::BG_ELEVATED.hsla())
            .border_b_1()
            .border_color(colours::BORDER)
            .text_scale(TextSize::Sm)
            .children(cells)
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .w(px(GUTTER as f32))
                    .h_full()
                    .bg(colours::BG_ELEVATED.hsla())
                    .border_r_1()
                    .border_color(colours::BORDER),
            )
    }

    fn cell(&self, at: Pos, x: f64, cx: &mut Context<Self>) -> AnyElement {
        let meta = &self.source.columns()[at.column];
        let value = self.source.cell(at.row, at.column);
        let kind = self.source.kind(at.column);
        let selected = self.selection.contains(at);
        let head = self.selection.head() == Some(at);
        let colour = match kind {
            _ if value.null => colours::FG_SUBTLE,
            ColumnKind::Number => colours::SYNTAX_NUMBER,
            ColumnKind::Boolean => colours::SYNTAX_KEYWORD,
            ColumnKind::Temporal => colours::SYNTAX_CONTROL,
            ColumnKind::Text => colours::FG,
        };
        let content = if value.null {
            mark("grid-null", text("NULL")).into_any_element()
        } else {
            text(drawn(&value.text)).into_any_element()
        };
        let cell = div()
            .id(("cell", at.column))
            .absolute()
            .top_0()
            .left(px(x as f32))
            .w(px(self.widths[at.column] as f32))
            .h_full()
            .flex()
            .items_center()
            .px(px(lengths::S_4))
            .border_r_1()
            .border_color(colours::GRID_LINE)
            .text_color(colour)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |grid, event: &MouseDownEvent, window, cx| {
                    grid.take_focus(window, cx);
                    grid.press_cell(at, event, cx);
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |grid, event: &MouseDownEvent, window, cx| {
                    grid.take_focus(window, cx);
                    grid.press_cell(at, event, cx);
                }),
            )
            .on_mouse_move(cx.listener(move |grid, event: &MouseMoveEvent, _, cx| {
                let dragging = event.pressed_button == Some(MouseButton::Left);
                if dragging && grid.resize.is_none() {
                    let next = grid.selection.move_to(at, true);
                    grid.select(next, cx);
                }
            }))
            .child(
                div()
                    .w_full()
                    .truncated(Truncate::End)
                    .when_right(kind == ColumnKind::Number)
                    .child(content),
            )
            .children(head.then(|| {
                mark(
                    "grid-focus",
                    div()
                        .absolute()
                        .inset_0()
                        .border_1()
                        .border_color(colours::FOCUS),
                )
            }));
        let cell = if selected {
            cell.bg(colours::SELECT.hsla())
        } else {
            cell
        };
        mark("grid-cell", cell)
            .data("column", meta.key.clone())
            .selected(selected)
            .masked(value.masked)
            .into_any_element()
    }

    fn row(
        &self,
        row: u64,
        y: f64,
        shown: &Range<usize>,
        start: f64,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let mut x = GUTTER + start - self.left;
        let mut cells = Vec::with_capacity(shown.len());
        for column in shown.clone() {
            cells.push(self.cell(Pos { row, column }, x, cx));
            x += self.widths[column];
        }
        // Drawn last: it covers cells scrolled under it.
        let gutter = div()
            .id("gutter")
            .absolute()
            .top_0()
            .left_0()
            .w(px(GUTTER as f32))
            .h_full()
            .flex()
            .items_center()
            .justify_end()
            .px(px(lengths::S_3))
            .bg(colours::BG_CHROME.hsla())
            .border_r_1()
            .border_color(colours::BORDER)
            .text_color(colours::FG_SUBTLE)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |grid, event: &MouseDownEvent, window, cx| {
                    grid.take_focus(window, cx);
                    let next = grid.selection.click_row(
                        row,
                        event.modifiers.shift,
                        event.modifiers.platform || event.modifiers.control,
                    );
                    grid.select(next, cx);
                }),
            )
            .child(text((row + 1).to_string()));
        let line = div()
            .id(("row", row))
            .absolute()
            .left_0()
            .top(px(y as f32))
            .w_full()
            .h(px(row_height() as f32))
            .border_b_1()
            .border_color(colours::GRID_LINE)
            .children(cells)
            .child(mark("grid-gutter-cell", gutter));
        mark("grid-row", line).data("row", row.to_string())
    }

    fn take_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus_handle(cx), cx);
    }

    fn focus_handle(&mut self, cx: &mut Context<Self>) -> FocusHandle {
        self.focus.get_or_insert_with(|| cx.focus_handle()).clone()
    }
}

/// Numbers line up on their last digit.
trait AlignRight: gpui::Styled + Sized {
    fn when_right(self, right: bool) -> Self {
        if right { self.text_right() } else { self }
    }
}

impl<E: gpui::Styled> AlignRight for E {}

impl Focusable for GridView {
    /// The handle exists from the first draw or the first call of [`GridView::focus`].
    fn focus_handle(&self, cx: &gpui::App) -> FocusHandle {
        self.focus.clone().unwrap_or_else(|| cx.focus_handle())
    }
}

impl Render for GridView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let focus = self.focus_handle(cx);
        let rows = self.source.row_count();
        let height = row_height();
        self.top = self.top.clamped(rows, height, self.size.1);
        let (shown, start) = layout::visible_columns(&self.widths, self.left, self.body_width());
        let visible = self.top.visible(rows, height, self.size.1);
        if visible.end == rows && rows > 0 && self.ended_at != Some(rows) {
            self.ended_at = Some(rows);
            cx.emit(GridEvent::NearEnd);
        }
        let lines: Vec<_> = visible
            .map(|row| {
                let y = (row - self.top.row) as f64 * height - self.top.offset;
                self.row(row, y, &shown, start, cx).into_any_element()
            })
            .collect();
        let grid = cx.entity();
        // The body's size is known only once painted.
        let measure = canvas(
            move |bounds, _, cx| {
                let size = (
                    f64::from(f32::from(bounds.size.width)),
                    f64::from(f32::from(bounds.size.height)),
                );
                grid.update(cx, |grid, cx| {
                    if grid.size != size {
                        grid.size = size;
                        cx.notify();
                    }
                });
            },
            |_, (), _, _| {},
        )
        .absolute()
        .size_full();
        let body = div()
            .id("body")
            .relative()
            .w_full()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .track_focus(&focus)
            .on_key_down(cx.listener(|grid, event: &KeyDownEvent, _, cx| {
                if grid.key(event, cx) {
                    cx.stop_propagation();
                }
            }))
            .on_scroll(cx.listener(move |grid, event: &ScrollEvent, _, cx| {
                let delta = event.delta.pixel_delta(px(height as f32));
                grid.scroll_by(
                    -f64::from(f32::from(delta.x)),
                    -f64::from(f32::from(delta.y)),
                    cx,
                );
                cx.stop_propagation();
            }))
            .child(measure)
            .children(lines);
        let host = div()
            .id("grid-host")
            .size_full()
            .flex()
            .flex_col()
            .text_scale(TextSize::Md)
            .text_color(colours::FG)
            .bg(colours::BG.hsla())
            .on_mouse_move(cx.listener(|grid, event: &MouseMoveEvent, _, cx| grid.moved(event, cx)))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|grid, _, _, _| grid.resize = None),
            )
            .child(self.header(&shown, start, cx))
            .child(mark("grid-viewport", body).focus(&focus));
        mark("grid-host", host)
    }
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;

    use super::*;
    use crate::{Cell, GridColumn};

    struct Million(Vec<GridColumn>);

    impl RowSource for Million {
        fn columns(&self) -> &[GridColumn] {
            &self.0
        }

        fn row_count(&self) -> u64 {
            1_000_000
        }

        fn cell(&self, row: u64, column: usize) -> Cell {
            Cell {
                text: format!("{row}:{column}").into(),
                null: column == 1,
                masked: false,
            }
        }
    }

    /// Keys reach the far end of a large source, and the view follows the cursor there.
    #[gpui::test]
    fn keys_move_the_selection_and_the_view(cx: &mut TestAppContext) {
        let columns = ["a", "b"].map(|name| GridColumn {
            key: name.into(),
            title: name.into(),
            type_name: "int4".into(),
        });
        let (grid, cx) = cx.add_window_view(|window, cx| {
            let mut grid = GridView::new(Rc::new(Million(columns.to_vec())));
            grid.take_focus(window, cx);
            grid
        });
        cx.run_until_parked();
        cx.simulate_keystrokes("down cmd-down shift-up shift-right");
        grid.read_with(cx, |grid, _| {
            assert_eq!(
                grid.selection_tsv().as_deref(),
                Some("999998:0\t\n999999:0\t")
            );
            assert!(grid.top.row > 999_000);
        });
    }
}
