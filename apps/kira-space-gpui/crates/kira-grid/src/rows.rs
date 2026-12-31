//! The body rows in view: gutter and cells.

use kira_ui::scale::{CHANGED_BAR_W, HAIRLINE, ICON_BOX};
use std::cell::Cell;
use std::ops::Range;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Context, Div, ElementId, InteractiveElement as _, IntoElement, MouseButton,
    MouseDownEvent, MouseMoveEvent, ParentElement as _, Point, SharedString, Stateful, Styled as _,
    canvas, div, prelude::FluentBuilder as _, px,
};
use kira_core::text::t;
use kira_i18n::Arg;
use kira_i18n::format;
use kira_i18n::messages::catalog::studio;
use kira_ui::controls::{ButtonSize, TINT, icon_button, tint};
use kira_ui::layout::backed;
use kira_ui::list::row_action;
use kira_ui::overlay::DelayedTooltip as _;
use kira_ui::overlay::tooltip::tooltip;
use kira_ui::search_match;
use kira_ui::tokens::{Colour, colours, lengths};
use kira_ui::{KiraStyle as _, TextSize, Truncate, faded, mark, text};

use crate::selection::Pos;
use crate::selection::Selection;
use crate::view::{GUTTER, GridMarks, GridView, drawn, row_height};
use crate::{ColumnKind, GridEvent, Match, NavKind, RowState};

/// The engine cuts a cell value past this.
const CELL_LIMIT: u32 = 64 * 1024;

/// A hovered row lifts its untinted cells.
const ROW_GROUP: &str = "grid-row";
const NAV_SIZE: f32 = ICON_BOX;
const NAV_PADDING: f32 = 24.0;
const DELETED_ALPHA: f32 = 0.5;

impl GridView {
    pub(crate) fn line(&self) -> Colour {
        if self.ruled {
            colours::GRID_LINE
        } else {
            colours::BORDER
        }
    }

    /// The rules of a body cell under its right one: a closed box in a ruled grid, else the bottom
    /// alone. The content of both starts one pixel in.
    fn ruled_box(&self, cell: Stateful<Div>, inset: f32) -> Stateful<Div> {
        let cell = cell.border_b(px(HAIRLINE));
        if self.ruled {
            cell.border_t(px(HAIRLINE))
                .border_l(px(HAIRLINE))
                .pl(px(inset))
        } else {
            cell.pt(px(HAIRLINE)).pl(px(inset + HAIRLINE))
        }
    }

    fn cell(&self, at: Pos, x: f64, state: RowState, cx: &mut Context<Self>) -> AnyElement {
        let meta = &self.source.columns()[at.column];
        let value = self.source.cell(at.row, at.column);
        let kind = self.source.kind(at.column);
        let found = self.source.matched(at.row, at.column);
        let selected = self.selection.contains(at);
        let head = self.selection.head() == Some(at);
        let colour = match kind {
            // On the current match's solid fill, any other ink is unreadable.
            _ if found == Match::Current => colours::BG,
            _ if value.staged => colours::WARN,
            _ if value.null => colours::FG_SUBTLE,
            _ if value.masked => colours::FG_MUTED,
            _ if !self.coloured => colours::FG,
            kind => kind.ink(),
        };
        if let Some(editor) = self.editor_at(at) {
            let host = cell_box(("cell", at.column), x, self.widths[at.column])
                .border(px(HAIRLINE))
                .border_color(colours::FOCUS)
                .child(div().size_full().child(editor));
            return mark(cell_mark(self.marks, state), host)
                .data("column", meta.key.clone())
                .selected(true)
                .into_any_element();
        }
        let content = if value.null {
            mark("grid-null", div().italic().child(text("NULL"))).into_any_element()
        } else {
            text(drawn(&value.text)).into_any_element()
        };
        let nav = self.source.nav(at.row, at.column).map(|kind| {
            let (name, glyph) = match kind {
                NavKind::Fk => ("fk", "arrow-right"),
                NavKind::Pk => ("pk", "references"),
            };
            let label = match kind {
                NavKind::Fk => studio::GRID_NAV_FK_LABEL,
                NavKind::Pk => studio::GRID_NAV_PK_LABEL,
            };
            let focus = self.nav_focus.get_or_init(|| cx.focus_handle()).clone();
            let grid = cx.weak_entity();
            // Where the button was drawn: a key press follows from there, as a click does.
            let drawn_at = Rc::new(Cell::new(Point::default()));
            let held = drawn_at.clone();
            let button = icon_button("cell-nav-button", glyph, t(cx, label, &[]))
                .size(ButtonSize::IconDense)
                .data("nav-kind", name)
                .focus_handle(&focus)
                .on_press(move |_, cx| {
                    let event = GridEvent::Nav {
                        row: at.row,
                        column: at.column,
                        at: held.get(),
                    };
                    grid.update(cx, |_, cx| cx.emit(event)).ok();
                });
            row_action(backed(colours::BG_ELEVATED, button).radius_sm())
                .id(("nav", at.column))
                .absolute()
                .left(px(lengths::S_2))
                .top(px((row_height() as f32 - HAIRLINE - NAV_SIZE) / 2.0))
                .capture_any_mouse_down(|_, window, _| window.prevent_default())
                .child(
                    canvas(
                        move |bounds, _, _| drawn_at.set(bounds.center()),
                        |_, (), _, _| {},
                    )
                    .absolute()
                    .size_full(),
                )
        });
        let body = div()
            .flex_1()
            .min_w_0()
            .truncated(Truncate::End)
            .child(content);
        let body = if kind == ColumnKind::Number {
            body.text_right()
        } else {
            body
        };
        let tint = match () {
            () if found == Match::Current => Some(colours::WARN.hsla()),
            () if found == Match::Found => Some(search_match()),
            () if selected => Some(colours::SELECT.hsla()),
            () => None,
        };
        // The nav button keeps its own room, so it never covers a value.
        let inset = if nav.is_some() {
            NAV_PADDING
        } else {
            lengths::S_4
        };
        let cell = lined(
            cell_box(("cell", at.column), x, self.widths[at.column]),
            self.line(),
        );
        let cell = self
            .ruled_box(cell, inset)
            .text_color(colour)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |grid, event: &MouseDownEvent, window, cx| {
                    grid.take_focus(window, cx);
                    grid.press_cell(at, event, cx);
                    // An insert cell is an input: one press types into it.
                    if state == RowState::Insert && event.click_count == 1 {
                        cx.emit(GridEvent::Activate {
                            row: at.row,
                            column: at.column,
                        });
                    }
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
                if dragging && grid.resize.is_none() && grid.drag.is_none() && grid.thumb.is_none()
                {
                    let next = grid.selection.move_to(at, true);
                    grid.select(next, cx);
                }
            }))
            .children((state == RowState::Insert).then(|| {
                mark("grid-cell-insert-input", div().absolute().inset_0())
                    .text_input(value.text.clone())
            }))
            .children(nav)
            .child(body)
            .children(hit(found))
            // The web puts the tip on the whole cell.
            .when_some(value.truncated.then(|| truncated_tip(cx)), |el, tip| {
                el.delayed_tooltip(tooltip(tip, None))
            })
            .children(value.truncated.then(|| {
                mark(
                    "grid-truncated",
                    div().flex_none().text_color(colours::WARN).child(text("…")),
                )
            }))
            .children(head.then(|| {
                // Where the keyboard goes; the selected fill alone shows it, as the web's cell.
                let ring = mark("grid-focus", div().absolute().inset_0());
                // The driver focuses through the handle; a click would move the selection.
                match &self.focus {
                    Some(handle) => ring.focus(handle),
                    None => ring,
                }
            }));
        let cell = match tint {
            Some(tint) => cell.bg(tint),
            None if state != RowState::Insert && state != RowState::Deleted => {
                cell.group_hover(ROW_GROUP, |s| s.bg(colours::BG_INPUT.hsla()))
            }
            None => cell,
        };
        let cell = mark(cell_mark(self.marks, state), cell)
            .data("column", meta.key.clone())
            .data("col-index", at.column.to_string())
            .selected(selected)
            .masked(value.masked)
            .flag("active", head)
            .flag("pending", value.staged);
        cell.into_any_element()
    }

    pub(crate) fn row(
        &self,
        row: u64,
        y: f64,
        shown: &Range<usize>,
        start: f64,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let state = self.source.row_state(row);
        // Measured from the gutter's edge: the cells are clipped there.
        let mut x = start - self.left;
        let mut cells = Vec::with_capacity(shown.len());
        for column in shown.clone() {
            cells.push(self.cell(Pos { row, column }, x, state, cx));
            x += self.widths[column];
        }
        let edge = match state {
            RowState::Clean => None,
            RowState::Edited => Some(colours::WARN),
            RowState::Deleted => Some(colours::ERROR),
            RowState::Insert => Some(colours::OK),
        };
        let gutter = self
            .ruled_box(div().id("gutter").border_r(px(HAIRLINE)), 0.0)
            .border_color(self.line())
            // A press here must not reach the cell scrolled beneath.
            .block_mouse_except_scroll()
            .absolute()
            .top_0()
            .left_0()
            .w(px(GUTTER as f32))
            .h_full()
            .flex()
            .items_center()
            .justify_end()
            .pr(px(lengths::S_4))
            .bg(colours::BG_ELEVATED.hsla())
            .text_color(colours::FG_SUBTLE)
            .text_scale(TextSize::Xs)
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
                    grid.start_selecting(event.position, cx);
                }),
            )
            .on_mouse_move(cx.listener(move |grid, event: &MouseMoveEvent, _, cx| {
                let dragging = event.pressed_button == Some(MouseButton::Left);
                if dragging && matches!(grid.selection, Selection::Rows { .. }) {
                    let next = grid.selection.click_row(row, true, false);
                    grid.select(next, cx);
                }
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |grid, event: &MouseDownEvent, window, cx| {
                    grid.take_focus(window, cx);
                    // The gutter always opens the row menu, so a cell selection gives way.
                    if !matches!(&grid.selection, Selection::Rows { rows, .. } if rows.contains(&row))
                    {
                        let next = grid.selection.click_row(row, false, false);
                        grid.select(next, cx);
                    }
                    cx.emit(GridEvent::Menu {
                        row,
                        column: 0,
                        at: event.position,
                    });
                }),
            )
            .children(edge.map(|colour| {
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .h_full()
                    .w(px(CHANGED_BAR_W))
                    .bg(colour.hsla())
            }))
            .child(text(self.source.gutter(row)));
        let line = div()
            .id(("row", row))
            .group(ROW_GROUP)
            .absolute()
            .left_0()
            .top(px(y as f32))
            .w_full()
            .h(px(row_height() as f32));
        let line = match state {
            RowState::Deleted => line.line_through(),
            RowState::Insert => line.bg(tint(colours::ACCENT, TINT)),
            RowState::Clean | RowState::Edited => line,
        };
        let cells = div()
            .absolute()
            .top_0()
            .bottom_0()
            .left(px(GUTTER as f32))
            .right_0()
            .overflow_hidden()
            .children(cells);
        let line = line.child(cells).child(mark(self.marks.gutter, gutter));
        let test = if state == RowState::Insert {
            "grid-row-insert"
        } else {
            self.marks.row
        };
        let alpha = if state == RowState::Deleted {
            DELETED_ALPHA
        } else {
            1.0
        };
        let name = match state {
            RowState::Clean => "clean",
            RowState::Edited => "edited",
            RowState::Deleted => "deleted",
            RowState::Insert => "insert",
        };
        let mut marked = mark(test, faded(line, alpha))
            .data("row", self.source.record(row).to_string())
            .data("pending", name);
        if let Some(id) = self.source.insert_id(row) {
            marked = marked.data("insert-id", id.to_string());
        }
        marked.into_any_element()
    }
}

fn cell_mark(marks: GridMarks, state: RowState) -> &'static str {
    if state == RowState::Insert {
        "grid-cell-insert"
    } else {
        marks.cell
    }
}

/// The mark over a cell the search found. The current match is a match too.
fn hit(found: Match) -> Option<impl IntoElement> {
    let current = match found {
        Match::None => return None,
        Match::Found => false,
        Match::Current => true,
    };
    let fill = || div().absolute().inset_0();
    let inner = current.then(|| mark("grid-search-match-current", fill()));
    Some(mark("grid-search-match", fill().children(inner)))
}

/// Why a cell shows only part of its value.
pub fn truncated_tip(cx: &App) -> SharedString {
    let size = format::bytes(f64::from(CELL_LIMIT));
    let args = [("size", Arg::from(size))];
    t(cx, studio::COMMON_CELL_TRUNCATED_TOOLTIP, &args).into()
}

/// The box of one column in a header or body row.
pub(crate) fn cell_box(id: impl Into<ElementId>, x: f64, width: f64) -> Stateful<Div> {
    div()
        .id(id)
        .absolute()
        .top_0()
        .left(px(x as f32))
        .w(px(width as f32))
        .h_full()
}

/// A cell's content line and its right rule.
pub(crate) fn lined(cell: Stateful<Div>, line: Colour) -> Stateful<Div> {
    cell.flex()
        .items_center()
        .gap(px(lengths::S_2))
        .px(px(lengths::S_4))
        .border_r(px(HAIRLINE))
        .border_color(line)
}
