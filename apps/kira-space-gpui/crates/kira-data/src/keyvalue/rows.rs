//! The field and value rows of the shown page.

use gpui::prelude::*;
use gpui::{AnyElement, AnyWindowHandle, App, Context, Role, SharedString, Window, div, px};
use kira_core::dialogs::context_menu::{Entry, MenuItem};
use kira_i18n::messages::catalog::{common, studio};
use kira_studio::page::{Chunk, ColumnDescriptor, KeyValuePage, RedisType, TypeClass};
use kira_ui::controls::badge;
use kira_ui::scale::KEY_FIELD_W;
use kira_ui::scale::{HAIRLINE, NUMBER_GUTTER_W};
use kira_ui::scroll::GUTTER as SCROLL_GUTTER;
use kira_ui::style::{KiraStyle as _, Truncate};
use kira_ui::table::{Cell, ColumnWidth, ListTable, list_table, table_column};
use kira_ui::tokens::colours;
use kira_ui::{Height, Space};
use kira_ui::{column, row};
use kira_ui::{mark, text};

use super::KeyValuePane;
use crate::find;
use crate::find::FindHost as _;
use crate::paged::{RowActs, RowStop, found_cell, row_list};
use crate::view::{self, copy_item, say, truncated_badge, view_action};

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
    celled(row(Space::S2), width)
}

/// The box of a value cell on `base`, which lays its pieces in a row.
pub(crate) fn celled<E: Styled>(base: E, width: Option<f32>) -> E {
    let cell = base
        .pad_x(Space::S4)
        .h_full()
        .border_r(px(HAIRLINE))
        .border_b(px(HAIRLINE))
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

/// Gutter, field and value.
fn list(page: Option<&KeyValuePage>, cx: &App) -> ListTable {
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
    let fixed = |width| ColumnWidth::Fixed(px(width));
    list_table([
        table_column("").width(fixed(NUMBER_GUTTER_W)).gutter(),
        table_column(field).width(fixed(KEY_FIELD_W)),
        table_column(value),
    ])
    .dividers()
    .ruled()
    .strong_heads()
    .head_height(Height::ControlLg)
}

impl KeyValuePane {
    fn row(&self, at: usize, stop: &RowStop, cx: &App) -> AnyElement {
        let Some(page) = &self.shown else {
            return div().into_any_element();
        };
        let shown = |chunk: &Chunk| shown_text(&chunk.text(at));
        // The web centres the two cells as one line of text each, not the row's height.
        let line = Height::ControlSm.px();
        let field = Cell::data(shown(&page.fields))
            .testid("keyvalue-field")
            .line(line);
        let mut value = row(Space::S2).min_w_0().overflow_hidden().child(
            div()
                .min_w_0()
                .truncated(Truncate::End)
                .child(text(shown(&page.values))),
        );
        if page.values.is_truncated(at) {
            let id = "keyvalue-truncated";
            value = value.child(truncated_badge(id, at, badge(id), cx));
        }
        let value = Cell::element(value)
            .data_font()
            .testid("keyvalue-value")
            .line(line);
        let selected = self.active == Some(at);
        let cells = [
            Cell::data((at + 1).to_string()),
            found_cell(field, self.find.matched_cell(at, 0)),
            found_cell(value, self.find.matched_cell(at, 1)),
        ];
        let row = list(Some(page), cx)
            .line(("keyvalue-row", at), cells, selected)
            .role(Role::ListBoxOption)
            .aria_selected(selected)
            .track_focus(&stop.focus);
        stop.mark(mark("keyvalue-row", row))
            .data("row", at.to_string())
            .selected(selected)
            .into_any_element()
    }

    fn row_menu(
        &mut self,
        row: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<MenuItem> {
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
        let mut items = vec![field, value];
        items.extend(self.write_items(window.window_handle(), cx));
        items
    }

    /// Download, edit and delete, each where the connection allows it. An edit that cannot run
    /// stays, saying why.
    fn write_items(&mut self, handle: AnyWindowHandle, cx: &mut Context<Self>) -> Vec<MenuItem> {
        let gates = self.gates(cx);
        let object = self.is_object();
        let stale = self.stale(cx);
        let id = self.host.connection_id.clone();
        let mut items = Vec::new();
        if gates.download {
            let entry = Entry::new(
                "download-object",
                say(common::ACTION_DOWNLOAD_LABEL, cx),
                "cloud-download",
            );
            items.push(MenuItem::Separator);
            items.push(view_action(entry, false, handle, cx, Self::download));
        }
        let can_update = view::write_gate(&id, "canUpdate", stale, cx).is_none();
        let can_delete = view::write_gate(&id, "canDelete", stale, cx).is_none();
        if !can_update && !can_delete {
            return items;
        }
        items.push(MenuItem::Separator);
        if can_update {
            let text = self
                .shown
                .as_ref()
                .is_some_and(|p| p.redis_type == RedisType::String);
            let off = match (object, text) {
                (true, _) => gates.edit,
                (false, true) => None,
                (false, false) => Some(say(studio::KEY_VALUE_EDIT_STRING_ONLY_TOOLTIP, cx)),
            };
            let entry = Entry {
                disabled: off.is_some(),
                ..Entry::new(
                    "edit-value",
                    off.unwrap_or_else(|| say(studio::KEY_VALUE_EDIT_VALUE_LABEL, cx)),
                    "edit",
                )
            };
            items.push(view_action(entry, false, handle, cx, Self::edit_value));
        }
        if can_delete {
            let label = if object {
                studio::KEY_VALUE_DELETE_OBJECT_LABEL
            } else {
                studio::KEY_VALUE_DELETE_KEY_LABEL
            };
            let entry = Entry::new("delete-key", say(label, cx), "trash");
            items.push(view_action(entry, true, handle, cx, Self::delete_key));
        }
        items
    }

    pub(super) fn table(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let head = list(self.shown.as_deref(), cx).head();
        let table = column(Space::S0).size_full().child(head);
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
                moved: Self::activate_row,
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
