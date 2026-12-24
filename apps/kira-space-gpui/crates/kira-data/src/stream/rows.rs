use std::rc::Rc;

use gpui::prelude::*;
use gpui::{AnyElement, App, Context, DragMoveEvent, Empty, Pixels, Point, Role, Window, div, px};
use kira_core::view::overlays::open_menu;
use kira_core::view::tree_panel::row_height;
use kira_i18n::messages::catalog::{common, studio};
use kira_studio::page::{Chunk, StreamPage};
use kira_studio::view_op::Status;
use kira_ui::controls::{badge, empty_state};
use kira_ui::list::{ListRow, virtual_list};
use kira_ui::tokens::colours;
use kira_ui::{mark, text};
use serde_json::json;

use super::StreamView;
use crate::find;
use crate::keyvalue::{cell, shown_text};
use crate::view::{copy_item, say, say_with};

pub(super) const COLUMNS: usize = 5;
const NAMES: [&str; COLUMNS] = ["key", "timestamp", "headers", "attrs", "body"];
const CELLS: [&str; COLUMNS] = [
    "stream-key",
    "stream-timestamp",
    "stream-headers",
    "stream-attrs",
    "stream-body",
];
/// The body takes what the sized columns leave.
const WIDTHS: [f32; COLUMNS - 1] = [160.0, 160.0, 140.0, 140.0];
const GUTTER: f32 = 40.0;
const MIN_WIDTH: f32 = 40.0;
const GRIP: f32 = 6.0;

/// The name and values of a column, in display order.
pub(super) fn column(page: &StreamPage, at: usize) -> (&'static str, &Chunk) {
    let chunk = match at {
        0 => &page.keys,
        1 => &page.timestamps,
        2 => &page.headers,
        3 => &page.attrs,
        _ => &page.bodies,
    };
    (NAMES[at.min(COLUMNS - 1)], chunk)
}

/// A column edge in the hand.
struct Resizing(usize);

/// A message as JSON: binary key and body stay marked as base64.
fn row_json(page: &StreamPage, row: usize) -> String {
    let value = |chunk: &Chunk| match (chunk.is_null(row), chunk.is_binary(row)) {
        (true, _) => serde_json::Value::Null,
        (false, true) => json!({ "base64": chunk.text(row) }),
        (false, false) => json!(chunk.text(row)),
    };
    let parsed = |chunk: &Chunk| {
        let text = chunk.text(row);
        serde_json::from_str::<serde_json::Value>(&text).unwrap_or_else(|_| json!(text))
    };
    let message = json!({
        "key": value(&page.keys),
        "headers": parsed(&page.headers),
        "attributes": parsed(&page.attrs),
        "timestamp": value(&page.timestamps),
        "body": value(&page.bodies),
    });
    serde_json::to_string_pretty(&message).unwrap_or_default()
}

impl StreamView {
    fn width(&self, at: usize) -> f32 {
        self.widths.get(NAMES[at]).copied().unwrap_or(WIDTHS[at])
    }

    fn drag_column(&mut self, event: &DragMoveEvent<Resizing>, cx: &mut Context<Self>) {
        let at = event.drag(cx).0;
        let start: f32 = GUTTER + (0..at).map(|before| self.width(before)).sum::<f32>();
        let x = f32::from(event.event.position.x - event.bounds.origin.x);
        let width = (x - start).round().max(MIN_WIDTH);
        self.widths.insert(NAMES[at].to_owned(), width);
        cx.notify();
    }

    fn header(&self, cx: &mut Context<Self>) -> AnyElement {
        let labels = [
            common::FIELD_KEY_LABEL,
            studio::STREAM_COLUMN_TIMESTAMP_LABEL,
            studio::HTTP_PANE_HEADERS_LABEL,
            studio::STREAM_COLUMN_ATTRIBUTES_LABEL,
            common::BODY_LABEL,
        ];
        let mut head = div()
            .flex_none()
            .flex()
            .h(px(28.0))
            .bg(colours::BG_ELEVATED.hsla())
            .child(cell(Some(GUTTER)));
        for (at, label) in labels.into_iter().enumerate() {
            let label = say(label, cx);
            if at == COLUMNS - 1 {
                head = head.child(cell(None).child(text(label)));
                continue;
            }
            let column = label.to_lowercase();
            let aria = say_with(
                studio::STREAM_RESIZE_COLUMN_ARIA,
                &[("column", column.as_str().into())],
                cx,
            );
            let grip = div()
                .id(("stream-column-resize", at))
                .role(Role::Splitter)
                .aria_label(aria)
                .absolute()
                .top_0()
                .bottom_0()
                .right_0()
                .w(px(GRIP))
                .cursor_col_resize()
                .on_drag(Resizing(at), |_, _, _, cx| cx.new(|_| Empty));
            let grip = mark(format!("stream-column-resize-{}", NAMES[at]), grip);
            head = head.child(
                cell(Some(self.width(at)))
                    .relative()
                    .child(text(label))
                    .child(grip),
            );
        }
        head.into_any_element()
    }

    fn value(&self, page: &StreamPage, row: usize, at: usize, cx: &App) -> gpui::Div {
        let (name, chunk) = column(page, at);
        let empty = chunk.is_null(row);
        let mut content = div().flex().items_center().gap_1().min_w_0();
        if empty && name == "body" {
            let null = say(studio::COMMON_NULL_VALUE_LABEL, cx);
            let null = div()
                .italic()
                .text_color(colours::FG_SUBTLE.hsla())
                .child(text(null));
            content = content.child(mark("stream-body-null", null));
        } else if empty && name == "key" {
            content = content.child(text(say(common::STATE_NONE_OPTION, cx)));
        } else {
            if chunk.is_binary(row) && (name == "key" || name == "body") {
                let id = if name == "key" {
                    "stream-key-binary"
                } else {
                    "stream-body-binary"
                };
                let label = say(studio::CELL_EDITOR_FORMAT_BASE64_LABEL, cx);
                content = content.child(badge(id).label(label));
            }
            content = content.child(text(shown_text(&chunk.text(row))));
            if chunk.is_truncated(row) {
                let status = say(studio::COMMON_TRUNCATED_STATUS, cx);
                content = content.child(badge("stream-truncated").label(status));
            }
        }
        let element = cell((at < COLUMNS - 1).then(|| self.width(at)));
        let element = match self.find.matched_cell(row, at) {
            Some(true) => element
                .bg(colours::SEARCH_MATCH_CURRENT.hsla())
                .text_color(colours::BG.hsla()),
            Some(false) => element.bg(kira_ui::search_match()),
            None => element,
        };
        element
            .when(empty && name == "key", |el| {
                el.italic().text_color(colours::FG_SUBTLE.hsla())
            })
            .child(content)
    }

    fn row(&self, at: usize, active: bool, view: &gpui::Entity<Self>, cx: &App) -> AnyElement {
        let Some(page) = &self.shown else {
            return div().into_any_element();
        };
        let selected = self.selected == Some(at);
        let mut row = div()
            .id(("stream-row", at))
            .role(Role::ListBoxOption)
            .aria_selected(selected)
            .flex()
            .size_full()
            .when(active || selected, |el| el.bg(colours::SELECT.hsla()))
            .child(cell(Some(GUTTER)).child(text((at + 1).to_string())));
        for (column, testid) in CELLS.into_iter().enumerate() {
            let view = view.clone();
            let value =
                self.value(page, at, column, cx)
                    .id((testid, at))
                    .on_click(move |_, _, cx| {
                        view.update(cx, |view, cx| {
                            view.selected = Some(at);
                            view.column = Some(column);
                            cx.notify();
                        });
                    });
            row = row.child(mark(testid, value));
        }
        mark("stream-row", row)
            .data("row-index", at.to_string())
            .into_any_element()
    }

    fn select_row(&mut self, row: usize, cx: &mut Context<Self>) {
        if self.selected != Some(row) {
            self.column = None;
        }
        self.selected = Some(row);
        cx.notify();
    }

    fn open_row_menu(
        &mut self,
        row: usize,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(page) = self.shown.clone() else {
            return;
        };
        let mut items = Vec::new();
        if !page.keys.is_null(row) {
            let page = page.clone();
            items.push(copy_item(
                "copy-key",
                studio::STREAM_COPY_KEY_LABEL,
                studio::STREAM_COPIED_KEY_ANNOUNCE,
                move || page.keys.text(row).into_owned(),
                cx,
            ));
        }
        if !page.bodies.is_null(row) {
            let page = page.clone();
            items.push(copy_item(
                "copy-body",
                studio::STREAM_COPY_BODY_LABEL,
                studio::STREAM_COPIED_BODY_ANNOUNCE,
                move || page.bodies.text(row).into_owned(),
                cx,
            ));
        }
        items.push(copy_item(
            "copy-row",
            studio::STREAM_COPY_ROW_LABEL,
            studio::STREAM_COPIED_ROW_ANNOUNCE,
            move || row_json(&page, row),
            cx,
        ));
        open_menu(window, at, items, cx);
    }

    /// What stands in for the rows: nothing read yet, or nothing there.
    fn no_rows(&self, cx: &App) -> AnyElement {
        let loading = self.state.status == Status::Loading;
        let (testid, icon, title) = if self.batch() && !self.polled {
            (
                "stream-poll-prompt",
                "arrow-swap",
                studio::STREAM_POLL_PROMPT_EMPTY,
            )
        } else if self.shown.is_none() && loading {
            ("stream-loading", "inbox", common::STATE_LOADING_LOADING)
        } else {
            ("stream-empty", "inbox", studio::STREAM_NO_MESSAGES_EMPTY)
        };
        let panel = empty_state(say(title, cx))
            .icon(icon)
            .loading(loading)
            .fill(true);
        mark(testid, div().size_full().child(panel)).into_any_element()
    }

    pub(super) fn table(&mut self, cx: &mut Context<Self>) -> AnyElement {
        if self.shown.as_ref().is_none_or(|p| p.row_count == 0) {
            return self.no_rows(cx);
        }
        let drawn = Rc::new(self.drawn_rows());
        if drawn.is_empty() {
            return find::no_matches::<Self>(cx);
        }
        let rows: Vec<ListRow> = drawn
            .iter()
            .map(|row| ListRow::new(row.to_string(), "stream-row"))
            .collect();
        let view = cx.entity();
        let render = {
            let (view, drawn) = (view.clone(), drawn.clone());
            move |row: kira_ui::list::RowCtx, _: &mut Window, cx: &mut App| {
                let at = drawn[row.index];
                view.read(cx).row(at, row.active, &view, cx)
            }
        };
        let select = {
            let (view, drawn) = (view.clone(), drawn.clone());
            move |index: usize, _: &mut Window, cx: &mut App| {
                let row = drawn[index];
                view.update(cx, |view, cx| view.select_row(row, cx));
            }
        };
        let menu = move |index: usize, at, window: &mut Window, cx: &mut App| {
            let row = drawn[index];
            view.update(cx, |view, cx| view.open_row_menu(row, at, window, cx));
        };
        let list = virtual_list("stream-rows", rows, row_height(cx), render)
            .handle(&self.list)
            .on_select(select)
            .on_menu(menu);
        let list = mark("virtual-list", div().flex_1().min_h_0().child(list));
        div()
            .id("stream-table")
            .flex()
            .flex_col()
            .size_full()
            .on_drag_move(cx.listener(|view, event, _, cx| view.drag_column(event, cx)))
            .on_drop(cx.listener(|view, _: &Resizing, _, cx| view.save(cx)))
            .child(self.header(cx))
            .child(list)
            .into_any_element()
    }
}
