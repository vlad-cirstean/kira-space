use gpui::prelude::*;
use std::collections::BTreeMap;

use gpui::{AnyElement, App, Context, Role, div, px};
use kira_core::dialogs::context_menu::MenuItem;
use kira_core::view::query_state::{QueryState, QueryVariant, query_state};
use kira_i18n::messages::catalog::{common, studio};
use kira_studio::page::{Chunk, StreamPage};
use kira_studio::view_op::Status;
use kira_ui::controls::{badge, empty_state, unbroken};
use kira_ui::scale::STREAM_COLUMN_MIN_W;
use kira_ui::scale::STREAM_COLUMN_WIDTHS;
use kira_ui::scale::{LIST_CELL_H, LIST_CELL_SM_H, NUMBER_GUTTER_W};
use kira_ui::style::{KiraStyle as _, TextSize};
use kira_ui::table::{
    Cell, ColumnDrag, ColumnGrip, ColumnSizes, ColumnWidth, ListTable, list_table, table_column,
};
use kira_ui::tokens::colours;
use kira_ui::{Height, Space};
use kira_ui::{mark, text};
use serde_json::json;

use super::StreamView;
use crate::find;
use crate::find::FindHost as _;
use crate::keyvalue::shown_text;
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
const GUTTER: f32 = NUMBER_GUTTER_W;

/// The sized columns at their saved widths.
pub(super) fn sizes(saved: BTreeMap<String, f32>, cx: &mut App) -> ColumnSizes {
    let columns = NAMES.into_iter().zip(STREAM_COLUMN_WIDTHS);
    ColumnSizes::new(columns, GUTTER, STREAM_COLUMN_MIN_W, saved, cx)
}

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
    fn grip(
        &self,
        at: usize,
        label: &str,
        view: &gpui::Entity<Self>,
        cx: &App,
    ) -> Option<ColumnGrip> {
        let name = NAMES[at];
        let column = label.to_lowercase();
        let aria = say_with(
            studio::STREAM_RESIZE_COLUMN_ARIA,
            &[("column", column.as_str().into())],
            cx,
        );
        let me = view.downgrade();
        let testid = format!("stream-column-resize-{name}");
        self.sizes.grip(name, testid, aria, move |by, _, cx| {
            me.update(cx, |view, cx| {
                view.sizes.step(name, by);
                view.save(cx);
                cx.notify();
            })
            .ok();
        })
    }

    fn value(&self, page: &StreamPage, row: usize, at: usize, cx: &App) -> Cell {
        let (name, chunk) = column(page, at);
        let empty = chunk.is_null(row);
        let mut content = kira_ui::row(Space::S2).min_w_0().whitespace_nowrap();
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
            content = content.child(unbroken(shown_text(&chunk.text(row))));
            if chunk.is_truncated(row) {
                let id = "stream-truncated";
                content = content.child(truncated_badge(id, row, badge(id), cx));
            }
        }
        let content = content
            .when(name == "body", |el| {
                el.text_scale(TextSize::Sm)
                    .text_color(colours::FG_MUTED.hsla())
            })
            .when(empty && name == "key", |el| {
                el.italic().text_color(colours::FG_SUBTLE.hsla())
            });
        // The web centres each cell as one line of text, not the row's height.
        let line = if name == "body" {
            LIST_CELL_SM_H
        } else {
            LIST_CELL_H
        };
        let cell = Cell::element(content).data_font().line(px(line));
        found(cell, self.find.matched_cell(row, at))
    }

    /// Gutter, the sized columns and the body.
    fn list(&self, cx: &App, view: Option<&gpui::Entity<Self>>) -> ListTable {
        let labels = [
            common::FIELD_KEY_LABEL,
            studio::STREAM_COLUMN_TIMESTAMP_LABEL,
            studio::HTTP_PANE_HEADERS_LABEL,
            studio::STREAM_COLUMN_ATTRIBUTES_LABEL,
            common::BODY_LABEL,
        ];
        let gutter = ColumnWidth::Fixed(px(GUTTER));
        let mut columns = vec![table_column("").width(gutter).gutter()];
        for (at, label) in labels.into_iter().enumerate() {
            let label = say(label, cx);
            let mut column = table_column(label.clone());
            // A row needs the widths alone; only the head draws the grips.
            if at < COLUMNS - 1 {
                let name = NAMES[at];
                column = column.width(ColumnWidth::Fixed(px(self.sizes.width(name))));
                if let Some(grip) = view.and_then(|view| self.grip(at, &label, view, cx)) {
                    column = column.sized(grip);
                }
            }
            columns.push(column);
        }
        list_table(columns)
            .dividers()
            .ruled()
            .strong_heads()
            .head_height(Height::ControlLg)
    }

    fn row(&self, at: usize, stop: &RowStop, view: &gpui::Entity<Self>, cx: &App) -> AnyElement {
        let Some(page) = &self.shown else {
            return div().into_any_element();
        };
        let selected = self.selected == Some(at);
        let mut cells = vec![Cell::data((at + 1).to_string()).line(px(LIST_CELL_SM_H))];
        for (column, testid) in CELLS.into_iter().enumerate() {
            // Each cell is a stop after its row, to pick the value by key as by click.
            let key = format!("{at}:{column}");
            let focus = self.cell_focus.row_focus(&key, stop.stop, cx);
            let view = view.clone();
            let mut cell = self.value(page, at, column, cx).testid(testid);
            if NAMES[column] == "body" && page.bodies.is_null(at) {
                let label = say(studio::STREAM_TOMBSTONE_TOOLTIP, cx);
                cell = cell.role(Role::ListBoxOption, label);
            }
            cells.push(
                cell.attr("col", NAMES[column])
                    .on_press(&focus, move |_, cx| {
                        view.update(cx, |view, cx| {
                            view.selected = Some(at);
                            view.cell = Some((at, column));
                            cx.notify();
                        });
                    }),
            );
        }
        let row = self
            .list(cx, None)
            .line(("stream-row-option", at), cells, selected)
            .font_data()
            .role(Role::ListBoxOption)
            .aria_selected(selected)
            .track_focus(&stop.focus);
        let option = stop
            .mark(mark("stream-row-option", row))
            .data("nav-key", at.to_string())
            .selected(selected)
            .role(Role::ListBoxOption, (at + 1).to_string());
        mark("stream-row", div().size_full().child(option))
            .data("row-index", at.to_string())
            .into_any_element()
    }

    /// The cell editor keeps its value: only a cell's press changes it.
    fn select_row(&mut self, row: usize, cx: &mut Context<Self>) {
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
            moved: Self::select_row,
            menu: Self::row_menu,
        };
        let list = row_list("stream-rows", "stream-row", drawn, &self.list, acts, cx);
        let list = mark("virtual-list", div().flex_1().min_h_0().child(list));
        let view = cx.entity();
        let head = self.list(cx, Some(&view)).head();
        kira_ui::column(Space::S0)
            .id("stream-table")
            .size_full()
            .on_drag_move(cx.listener(|view, event, _, cx| {
                if view.sizes.drag(event, cx) {
                    cx.notify();
                }
            }))
            .on_drop(cx.listener(|view, drag: &ColumnDrag, _, cx| {
                if view.sizes.owns(drag) {
                    view.save(cx);
                }
            }))
            .child(head)
            .child(list)
            .into_any_element()
    }
}
