//! The field and value rows of the shown page.

use gpui::prelude::*;
use gpui::{AnyElement, App, Context, Role, SharedString, div, px};
use gpui_component::ActiveTheme as _;
use kira_core::dialogs::context_menu::MenuItem;
use kira_i18n::messages::catalog::{common, studio};
use kira_studio::page::{Chunk, ColumnDescriptor, KeyValuePage, RedisType, TypeClass};
use kira_ui::controls::badge;
use kira_ui::scroll::GUTTER as SCROLL_GUTTER;
use kira_ui::tokens::{colours, lengths};
use kira_ui::{mark, text};

use super::KeyValuePane;
use crate::find;
use crate::find::FindHost as _;
use crate::paged::{RowActs, RowStop, found, row_list};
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

/// A row of field and value cells, as a list option.
pub(crate) fn option_row(
    id: (&'static str, usize),
    selected: bool,
    stop: &RowStop,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .role(Role::ListBoxOption)
        .aria_selected(selected)
        .track_focus(&stop.focus)
        .flex()
        .size_full()
        .when(selected, |el| el.bg(colours::SELECT.hsla()))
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
        .h(px(lengths::CONTROL_H_LG))
        .bg(colours::BG_ELEVATED.hsla())
        .text_size(px(11.0))
        .child(cell(Some(GUTTER)))
        .child(cell(Some(FIELD)).child(text(field)))
        .child(cell(None).child(text(value)))
}

impl KeyValuePane {
    fn row(&self, at: usize, stop: &RowStop, cx: &App) -> AnyElement {
        let Some(page) = &self.shown else {
            return div().into_any_element();
        };
        let line = |chunk: &Chunk| shown_text(&chunk.text(at));
        let data = cx.theme().mono_font_family.clone();
        let data_cell = |width| cell(width).font_family(data.clone());
        let field = found(data_cell(Some(FIELD)), self.find.matched_cell(at, 0));
        let value = found(data_cell(None), self.find.matched_cell(at, 1));
        let number = data_cell(Some(GUTTER))
            .justify_end()
            .bg(colours::BG_ELEVATED.hsla())
            .text_size(px(11.0))
            .text_color(colours::FG_SUBTLE.hsla());
        let mut value = value.child(text(line(&page.values)));
        if page.values.is_truncated(at) {
            let status = say(studio::COMMON_TRUNCATED_STATUS, cx);
            value = value.child(badge("keyvalue-truncated").label(status));
        }
        // The web centres the two cells as one line of text each, not the row's height.
        let (field, value) = (
            field.h_auto().self_center().line_height(px(18.0)),
            value.h_auto().self_center().line_height(px(18.0)),
        );
        let selected = self.selected == Some(at);
        let row = option_row(("keyvalue-row", at), selected, stop)
            .child(number.child(text((at + 1).to_string())))
            .child(mark(
                "keyvalue-field",
                field.child(text(line(&page.fields))),
            ))
            .child(mark("keyvalue-value", value));
        stop.mark(mark("keyvalue-row", row))
            .data("row", at.to_string())
            .selected(selected)
            .into_any_element()
    }

    fn row_menu(&self, row: usize, cx: &App) -> Vec<MenuItem> {
        let Some(page) = self.shown.clone() else {
            return Vec::new();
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
        vec![field, value]
    }

    pub(super) fn table(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let mut table = div().flex().flex_col().size_full();
        table = table.child(header(self.shown.as_deref(), cx));
        let drawn = self.drawn_rows();
        let loaded = self.shown.as_ref().map_or(0, |p| p.row_count);
        let body = if loaded == 0 {
            self.loading_panel(cx)
        } else if drawn.is_empty() {
            find::no_matches::<Self>(cx)
        } else {
            let acts = RowActs {
                draw: |view: &Self, at, stop, _, cx| view.row(at, stop, cx),
                select: Self::select_row,
                menu: Self::row_menu,
            };
            row_list("keyvalue-rows", "keyvalue-row", drawn, &self.list, acts, cx)
        };
        // The web's list keeps its scrollbar's gutter.
        let list = div().flex_1().min_h_0().pr(px(SCROLL_GUTTER)).child(body);
        let list = mark("keyvalue-list", list);
        table.child(list).into_any_element()
    }
}
