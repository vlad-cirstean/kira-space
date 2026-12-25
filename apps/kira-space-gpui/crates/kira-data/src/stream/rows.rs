use gpui::prelude::*;
use gpui::{AnyElement, App, Context, DragMoveEvent, Empty, Role, div, px};
use kira_core::dialogs::context_menu::MenuItem;
use kira_core::view::query_state::{QueryState, QueryVariant, query_state};
use kira_i18n::messages::catalog::{common, studio};
use kira_studio::page::{Chunk, StreamPage};
use kira_studio::view_op::Status;
use kira_ui::controls::clipped;
use kira_ui::controls::{badge, empty_state};
use kira_ui::scale::STREAM_COLUMN_MIN_W;
use kira_ui::scale::STREAM_COLUMN_WIDTHS;
use kira_ui::scale::{HAIRLINE, NUMBER_GUTTER_W, STREAM_BODY_LINE, STREAM_CELL_LINE};
use kira_ui::style::{KiraStyle as _, TextSize};
use kira_ui::tokens::colours;
use kira_ui::tokens::lengths;
use kira_ui::{Height, Space};
use kira_ui::{mark, text};
use serde_json::json;

use super::StreamView;
use crate::find;
use crate::find::FindHost as _;
use crate::keyvalue::{cell, option_row, shown_text};
use crate::paged::{RowActs, RowStop, found, row_list};
use crate::view::{copy_item, say, say_with, truncated_badge};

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
const WIDTHS: [f32; COLUMNS - 1] = STREAM_COLUMN_WIDTHS;
const GUTTER: f32 = NUMBER_GUTTER_W;
const GRIP: f32 = lengths::S_3;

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
        let width = (x - start).round().max(STREAM_COLUMN_MIN_W);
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
            .tall(Height::Row)
            .bg(colours::BG_ELEVATED.hsla())
            .text_scale(TextSize::Sm)
            .border_b(px(HAIRLINE))
            .border_color(colours::BORDER.hsla())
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
        let mut content = kira_ui::row(Space::S2).min_w_0();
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
            content = content.child(clipped(shown_text(&chunk.text(row))));
            if chunk.is_truncated(row) {
                let id = "stream-truncated";
                content = content.child(truncated_badge(id, row, badge(id), cx));
            }
        }
        let element = cell((at < COLUMNS - 1).then(|| self.width(at)));
        let element = found(element, self.find.matched_cell(row, at));
        // The web centres each cell as one line of text, not the row's height.
        element
            .h_auto()
            .self_center()
            .line_height(px(if name == "body" {
                STREAM_BODY_LINE
            } else {
                STREAM_CELL_LINE
            }))
            .when(name == "body", |el| {
                el.text_scale(TextSize::Sm)
                    .text_color(colours::FG_MUTED.hsla())
            })
            .when(empty && name == "key", |el| {
                el.italic().text_color(colours::FG_SUBTLE.hsla())
            })
            .child(content)
    }

    fn row(&self, at: usize, stop: &RowStop, view: &gpui::Entity<Self>, cx: &App) -> AnyElement {
        let Some(page) = &self.shown else {
            return div().into_any_element();
        };
        let selected = self.selected == Some(at);
        let mut row = option_row(("stream-row-option", at), selected, stop)
            .font_data()
            .border_b(px(HAIRLINE))
            .border_color(colours::BORDER.hsla())
            .child(
                cell(Some(GUTTER))
                    .justify_end()
                    .bg(colours::BG_ELEVATED.hsla())
                    .text_scale(TextSize::Sm)
                    .text_color(colours::FG_SUBTLE.hsla())
                    .child(text((at + 1).to_string())),
            );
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
            row = row.child(mark(testid, value).font_data());
        }
        let option = stop
            .mark(mark("stream-row-option", row))
            .data("nav-key", at.to_string())
            .selected(selected)
            .role(Role::ListBoxOption, (at + 1).to_string());
        mark("stream-row", div().size_full().child(option))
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

    fn row_menu(
        &mut self,
        row: usize,
        _: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) -> Vec<MenuItem> {
        let Some(page) = self.shown.clone() else {
            return Vec::new();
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
        items
    }

    /// What stands in for the rows: nothing read yet, or nothing there.
    fn no_rows(&self, cx: &App) -> AnyElement {
        let loading = self.state.status == Status::Loading;
        if self.shown.is_none() && loading && (!self.batch() || self.polled) {
            let state = query_state(QueryVariant::Pane, QueryState::Loading, cx).element();
            return mark("stream-loading", div().size_full().child(state)).into_any_element();
        }
        let (testid, icon, title) = if self.batch() && !self.polled {
            (
                "stream-poll-prompt",
                "arrow-swap",
                studio::STREAM_POLL_PROMPT_EMPTY,
            )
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
        let drawn = self.drawn_rows();
        if drawn.is_empty() {
            return find::no_matches::<Self>(cx);
        }
        let acts = RowActs {
            draw: Self::row,
            select: Self::select_row,
            menu: Self::row_menu,
        };
        let list = row_list("stream-rows", "stream-row", drawn, &self.list, acts, cx);
        let list = mark("virtual-list", div().flex_1().min_h_0().child(list));
        kira_ui::column(Space::S0)
            .id("stream-table")
            .size_full()
            .on_drag_move(cx.listener(|view, event, _, cx| view.drag_column(event, cx)))
            .on_drop(cx.listener(|view, _: &Resizing, _, cx| view.save(cx)))
            .child(self.header(cx))
            .child(list)
            .into_any_element()
    }
}
