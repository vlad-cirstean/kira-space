//! The header row: select zone, name, key badge, sort control, resize handle and the corner.

use kira_ui::overlay::DelayedTooltip as _;
use kira_ui::scale::{HAIRLINE, RESIZE_LINE, SORT_ARROW};
use std::ops::Range;

use gpui::{
    AnyElement, Context, InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent,
    MouseMoveEvent, ParentElement as _, SharedString, Styled as _, div,
    prelude::FluentBuilder as _, px,
};
use kira_ui::overlay::tooltip::{tooltip_card, tooltip_of};
use kira_ui::tokens::{colours, lengths};
use kira_ui::{KiraStyle as _, TextSize, Truncate, icon, mark, text};

use crate::rows::{cell_box, lined};
use crate::view::{Drag, GUTTER, GridView, Resize, row_height};
use crate::{GridEvent, KeyMark};

const RESIZE_HANDLE: f32 = lengths::S_3;

impl GridView {
    pub(crate) fn header(
        &self,
        shown: &Range<usize>,
        start: f64,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        // Its bottom rule adds to a row's height.
        let height = row_height() as f32 + HAIRLINE;
        let mut x = GUTTER + start - self.left;
        let mut cells = Vec::with_capacity(shown.len());
        for column in shown.clone() {
            cells.push(self.header_cell(column, x, cx));
            x += self.widths[column];
        }
        cells.extend(self.outside_header_cells(shown));
        let all = self.all_selected();
        let corner = div()
            .id("select-all")
            .block_mouse_except_scroll()
            .absolute()
            .top_0()
            .left_0()
            .w(px(GUTTER as f32))
            .h_full()
            .bg(colours::BG_ELEVATED.hsla())
            .border_r(px(HAIRLINE))
            .border_color(self.line())
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|grid, _, window, cx| {
                    grid.take_focus(window, cx);
                    grid.select_all(cx);
                }),
            )
            .children(all.then(|| div().absolute().inset_0().bg(colours::SELECT.hsla())));
        div()
            .relative()
            .w_full()
            .h(px(height))
            .flex_none()
            .overflow_hidden()
            .bg(colours::BG_ELEVATED.hsla())
            .border_b(px(HAIRLINE))
            .border_color(self.line())
            .text_scale(TextSize::Sm)
            .children(cells)
            .child(mark("grid-select-all", corner))
            .into_any_element()
    }

    /// Bare marked boxes for the columns out of view, so each column stays locatable.
    fn outside_header_cells(&self, shown: &Range<usize>) -> Vec<AnyElement> {
        let columns = self.source.columns();
        let mut x = GUTTER - self.left;
        let mut cells = Vec::new();
        for (column, &width) in self.widths.iter().enumerate() {
            if !shown.contains(&column) {
                let cell = div()
                    .absolute()
                    .top_0()
                    .left(px(x as f32))
                    .w(px(width as f32))
                    .h_full();
                let key = columns[column].key.clone();
                cells.push(
                    mark(self.marks.header, cell)
                        .data("column", key)
                        .into_any_element(),
                );
            }
            x += width;
        }
        cells
    }

    fn header_cell(&self, column: usize, x: f64, cx: &mut Context<Self>) -> AnyElement {
        let meta = &self.source.columns()[column];
        let info = self.source.header(column);
        let width = self.widths[column];
        // The web's line: grey under the pointer, one step up while dragged.
        let pressed = self.resize.is_some_and(|resize| resize.column == column);
        let line = div()
            .mx_auto()
            .w(px(RESIZE_LINE))
            .h_full()
            .when(pressed, |line| line.bg(colours::RESIZE_ACTIVE.hsla()))
            .when(!pressed, |line| {
                line.group_hover("grid-resize", |s| s.bg(colours::RESIZE_HOVER.hsla()))
            });
        let handle = div()
            .id(("resize", column))
            .group("grid-resize")
            .child(mark("grid-resize-line", line))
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
                    // The next paint follows the pointer over the window.
                    cx.notify();
                }),
            );
        let select = div()
            .id(("header-select", column))
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .items_center()
            .gap(px(lengths::S_2))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncated(Truncate::End)
                    .child(mark("grid-column-name", text(meta.title.clone()))),
            )
            .children(info.key.map(|(key, label)| {
                let (flag, colour) = match key {
                    KeyMark::Primary => ("pk", colours::WARN),
                    KeyMark::Foreign => ("fk", colours::INFO),
                };
                let badge = div().flex_none().text_color(colour).child(text(label));
                mark("grid-header-key", badge).flag(flag, true)
            }))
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
                    grid.drag = Some(Drag {
                        from: column,
                        x: event.position.x,
                        over: None,
                        moved: false,
                    });
                }),
            );
        let sort = info.sortable.then(|| {
            let colour = match info.sort {
                Some(_) => colours::FG,
                None => colours::FG_SUBTLE,
            };
            let button = div()
                .id(("header-sort", column))
                .flex()
                .flex_none()
                .items_center()
                .text_color(colour)
                .child(match info.sort {
                    Some((false, _)) => mark("grid-sort-asc", icon("arrow-up")).into_any_element(),
                    Some((true, _)) => {
                        mark("grid-sort-desc", icon("arrow-down")).into_any_element()
                    }
                    // At rest both arrows stack, small, as the web header draws them.
                    None => div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(HAIRLINE))
                        .child(icon("arrow-up").size(SORT_ARROW))
                        .child(icon("arrow-down").size(SORT_ARROW))
                        .into_any_element(),
                })
                .children(
                    info.sort
                        .and_then(|(_, order)| order)
                        .map(|order| text(order.to_string())),
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |_, event: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        cx.emit(GridEvent::Sort {
                            column,
                            additive: event.modifiers.shift,
                        });
                    }),
                );
            mark("grid-header-sort", button)
        });
        let dragged = self.drag.filter(|d| d.moved);
        let target = dragged.is_some_and(|d| d.over == Some(column) && d.from != column);
        let mut tip = meta.tip.clone();
        tip.meta = Some(meta.type_name.clone()).filter(|name| !name.is_empty());
        let plain = SharedString::from(tip.plain(&meta.title));
        let cell = lined(cell_box(("header", column), x, width), self.line())
            .delayed_tooltip(tooltip_of(tooltip_card(meta.title.clone()).attribute(tip)))
            .on_mouse_move(cx.listener(move |grid, _: &MouseMoveEvent, _, cx| {
                if let Some(drag) = &mut grid.drag
                    && drag.moved
                    && drag.over != Some(column)
                {
                    drag.over = Some(column);
                    cx.notify();
                }
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |_, event: &MouseDownEvent, _, cx| {
                    cx.emit(GridEvent::HeaderMenu {
                        column,
                        at: event.position,
                    });
                }),
            )
            .child(mark("grid-header-select", select))
            .children(sort)
            .child(mark("grid-resize-handle", handle));
        let cell = if target {
            cell.bg(colours::SELECT.hsla())
        } else {
            cell
        };
        let marked = mark(self.marks.header, cell)
            .data("column", meta.key.clone())
            .data("kira-tip", plain.clone())
            .role(gpui::Role::ColumnHeader, plain)
            .dragging(dragged.is_some_and(|d| d.from == column));
        match info.sort {
            Some((false, _)) => marked.data("sort", "asc"),
            Some((true, _)) => marked.data("sort", "desc"),
            None => marked,
        }
        .into_any_element()
    }
}
