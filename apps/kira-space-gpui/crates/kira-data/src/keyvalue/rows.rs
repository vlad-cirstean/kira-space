//! The field and value rows of the shown page.

use std::rc::Rc;

use gpui::prelude::*;
use gpui::{AnyElement, App, Context, Pixels, Point, Role, SharedString, Window, div, px};
use kira_core::view::overlays::open_menu;
use kira_core::view::tree_panel::row_height;
use kira_i18n::messages::catalog::{common, studio};
use kira_studio::page::{Chunk, ColumnDescriptor, KeyValuePage, RedisType, TypeClass};
use kira_ui::controls::badge;
use kira_ui::list::{ListRow, virtual_list};
use kira_ui::tokens::colours;
use kira_ui::{mark, text};

use super::KeyValuePane;
use crate::find;
use crate::view::{copy_item, say};

const GUTTER: f32 = 40.0;
const FIELD: f32 = 224.0;
/// Longer text freezes the shaper; the editor, copy and search keep all of it.
const SHOWN_CHARS: usize = 2_000;

pub(crate) fn shown_text(text: &str) -> String {
    match text.char_indices().nth(SHOWN_CHARS) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_owned(),
    }
}

/// The value column as the cell editor describes it.
pub(crate) fn value_column(name: String, data_type: String) -> ColumnDescriptor {
    ColumnDescriptor {
        name,
        data_type,
        type_class: TypeClass::Text,
        nullable: false,
        is_primary_key: false,
        generated: false,
    }
}

pub(crate) fn cell(width: Option<f32>) -> gpui::Div {
    let cell = div()
        .flex()
        .items_center()
        .gap_1()
        .px_2()
        .h_full()
        .border_r_1()
        .border_b_1()
        .border_color(colours::BORDER.hsla())
        .overflow_hidden()
        .whitespace_nowrap();
    match width {
        Some(width) => cell.flex_none().w(px(width)),
        None => cell.flex_1().min_w_0(),
    }
}

fn header(page: Option<&KeyValuePage>, cx: &App) -> gpui::Div {
    let kind = page.map(|p| p.redis_type);
    let field = match kind {
        Some(RedisType::String) => SharedString::default(),
        Some(RedisType::List) => say(studio::KEY_VALUE_COLUMN_INDEX_LABEL, cx),
        _ => say(studio::KEY_VALUE_COLUMN_FIELD_LABEL, cx),
    };
    let value = match kind {
        Some(RedisType::Zset) => say(studio::KEY_VALUE_COLUMN_SCORE_LABEL, cx),
        _ => say(common::FIELD_VALUE_LABEL, cx),
    };
    div()
        .flex_none()
        .flex()
        .h(px(28.0))
        .bg(colours::BG_ELEVATED.hsla())
        .child(cell(Some(GUTTER)))
        .child(cell(Some(FIELD)).child(text(field)))
        .child(cell(None).child(text(value)))
}

impl KeyValuePane {
    /// The text of a match cell, tinted for the find bar.
    fn found(&self, element: gpui::Div, row: usize, column: usize) -> gpui::Div {
        match self.find.matched_cell(row, column) {
            Some(true) => element
                .bg(colours::SEARCH_MATCH_CURRENT.hsla())
                .text_color(colours::BG.hsla()),
            Some(false) => element.bg(kira_ui::search_match()),
            None => element,
        }
    }

    fn row(&self, at: usize, active: bool, cx: &App) -> AnyElement {
        let Some(page) = &self.shown else {
            return div().into_any_element();
        };
        let line = |chunk: &Chunk| shown_text(&chunk.text(at));
        let field = self.found(cell(Some(FIELD)), at, 0);
        let value = self.found(cell(None), at, 1);
        let mut value = value.child(mark(
            "keyvalue-value",
            div().child(text(line(&page.values))),
        ));
        if page.values.is_truncated(at) {
            let status = say(studio::COMMON_TRUNCATED_STATUS, cx);
            value = value.child(badge("keyvalue-truncated").label(status));
        }
        let selected = self.selected == Some(at);
        let row = div()
            .id(("keyvalue-row", at))
            .role(Role::ListBoxOption)
            .aria_selected(selected)
            .flex()
            .size_full()
            .when(active, |el| el.bg(colours::SELECT.hsla()))
            .child(cell(Some(GUTTER)).child(text((at + 1).to_string())))
            .child(field.child(mark(
                "keyvalue-field",
                div().child(text(line(&page.fields))),
            )))
            .child(value);
        mark("keyvalue-row", row)
            .data("row", at.to_string())
            .into_any_element()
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
        let field = copy_item(
            "copy-field",
            studio::KEY_VALUE_COPY_FIELD_LABEL,
            studio::KEY_VALUE_COPIED_FIELD_ANNOUNCE,
            {
                let page = page.clone();
                move || page.fields.text(row).into_owned()
            },
            cx,
        );
        let value = copy_item(
            "copy-value",
            common::ACTION_COPY_VALUE_LABEL,
            common::COPY_COPIED_VALUE_ANNOUNCE,
            move || page.values.text(row).into_owned(),
            cx,
        );
        open_menu(window, at, vec![field, value], cx);
    }

    pub(super) fn table(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let mut table = div().flex().flex_col().size_full();
        table = table.child(header(self.shown.as_deref(), cx));
        let drawn = Rc::new(self.drawn_rows());
        let loaded = self.shown.as_ref().map_or(0, |p| p.row_count);
        let body = if loaded == 0 {
            self.loading_panel(cx)
        } else if drawn.is_empty() {
            find::no_matches::<Self>(cx)
        } else {
            let rows: Vec<ListRow> = drawn
                .iter()
                .map(|row| ListRow::new(row.to_string(), "keyvalue-row"))
                .collect();
            let view = cx.entity();
            let render = {
                let (view, drawn) = (view.clone(), drawn.clone());
                move |row: kira_ui::list::RowCtx, _: &mut Window, cx: &mut App| {
                    let at = drawn[row.index];
                    view.read(cx).row(at, row.active, cx)
                }
            };
            let select = {
                let (view, drawn) = (view.clone(), drawn.clone());
                move |index: usize, _: &mut Window, cx: &mut App| {
                    let row = drawn[index];
                    view.update(cx, |view, cx| view.select_row(row, cx));
                }
            };
            let menu = {
                let drawn = drawn.clone();
                move |index: usize, at, window: &mut Window, cx: &mut App| {
                    let row = drawn[index];
                    view.update(cx, |view, cx| view.open_row_menu(row, at, window, cx));
                }
            };
            virtual_list("keyvalue-rows", rows, row_height(cx), render)
                .handle(&self.list)
                .on_select(select)
                .on_menu(menu)
                .into_any_element()
        };
        let list = div().flex_1().min_h_0().child(body);
        let list = mark("keyvalue-list", list);
        table.child(list).into_any_element()
    }
}
