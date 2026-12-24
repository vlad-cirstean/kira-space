//! The pane's badge line, toolbar and the tab's refresh and stop bar.

use gpui::prelude::*;
use gpui::{AnyElement, App, Context, SharedString, Window, div, px};
use kira_core::shortcuts::{ShortcutId, chord};
use kira_core::stores::Shared;
use kira_i18n::Arg;
use kira_i18n::format::{bytes, compact_duration, count_float};
use kira_i18n::messages::catalog::{common, studio};
use kira_studio::Connections;
use kira_studio::page::{RedisType, Strategy};
use kira_studio::view_op::Status;
use kira_ui::controls::{BadgeVariant, ButtonVariant, Tone, action_button, badge};
use kira_ui::overlay::tooltip_card;
use kira_ui::{mark, text};

use super::KeyValuePane;
use crate::pager;
use crate::run_state::run_state;
use crate::view::{say, say_with};

pub(super) fn type_name(kind: RedisType) -> &'static str {
    match kind {
        RedisType::String => "string",
        RedisType::Hash => "hash",
        RedisType::List => "list",
        RedisType::Set => "set",
        RedisType::Zset => "zset",
        RedisType::Stream => "stream",
        RedisType::Object => "object",
    }
}

fn button(
    id: &'static str,
    icon: &'static str,
    label: SharedString,
) -> kira_ui::controls::ActionButton {
    action_button(id)
        .icon(icon)
        .variant(ButtonVariant::Toolbar)
        .tooltip(tooltip_card(label))
}

fn row() -> gpui::Div {
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap_1()
        .px_2()
        .h(px(30.0))
}

impl KeyValuePane {
    fn press(
        cx: &mut Context<Self>,
        run: fn(&mut Self, &mut Window, &mut Context<Self>),
    ) -> impl Fn(&mut Window, &mut App) + 'static {
        let view = cx.entity();
        move |window, cx| view.update(cx, |view, cx| run(view, window, cx))
    }

    pub(super) fn chrome_bar(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let loading = self.state.status == Status::Loading;
        let refresh = button(
            "keyvalue-refresh",
            "refresh",
            say(common::ACTION_REFRESH_LABEL, cx),
        )
        .shortcut(chord(ShortcutId::ViewRefresh, cx))
        .on_press(Self::press(cx, |view, _, cx| view.refresh(cx)));
        let mut stop = button(
            "keyvalue-stop",
            "debug-stop",
            say(common::ACTION_STOP_LABEL, cx),
        )
        .disabled(!loading)
        .on_press(Self::press(cx, |view, _, cx| view.stop(cx)));
        if loading {
            stop = stop.tone(Tone::Error);
        }
        row()
            .child(refresh)
            .child(stop)
            .child(run_state(&self.host.view_key, &self.tr, &mut self.tick, cx))
            .into_any_element()
    }

    pub(super) fn badges(&self, cx: &App) -> Option<AnyElement> {
        let page = self.shown.as_ref()?;
        let plain = |id: &'static str, label: String| badge(id).label(label).data_font(true);
        let mut line = row().child(plain(
            "keyvalue-type",
            type_name(page.redis_type).to_owned(),
        ));
        if page.redis_type != RedisType::Object {
            let label = match page.ttl_ms {
                None => say(studio::KEY_VALUE_NO_EXPIRY_STATUS, cx).to_string(),
                Some(ms) => {
                    let time = compact_duration(&self.tr, ms, true);
                    let args = [("time", Arg::from(time.as_str()))];
                    say_with(common::EXPIRES_STATUS, &args, cx)
                }
            };
            let variant = match page.ttl_ms {
                Some(_) => BadgeVariant::Warn,
                None => BadgeVariant::Chip,
            };
            line = line.child(
                plain("keyvalue-ttl", label)
                    .variant(variant)
                    .icon("history"),
            );
        }
        let memory = page.memory_bytes.map_or_else(
            || say(studio::KEY_VALUE_MEMORY_UNKNOWN_STATUS, cx).to_string(),
            bytes,
        );
        line = line.child(plain("keyvalue-memory", memory));
        let connections = Shared::<Connections>::try_get(cx);
        if let Some(record) = connections.and_then(|c| c.read(cx).record(&self.host.connection_id))
        {
            let message = if record.read_only {
                common::STATE_READ_ONLY_STATUS
            } else {
                studio::GRID_WRITABLE_STATUS
            };
            line = line.child(badge("keyvalue-writable").label(say(message, cx)));
        }
        Some(mark("keyvalue-badges", line).into_any_element())
    }

    /// Add, edit, delete and, for an object, download.
    fn writes(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let gates = self.gates(cx);
        let object = self.is_object();
        let delete = if object {
            studio::KEY_VALUE_DELETE_OBJECT_TOOLTIP
        } else {
            studio::KEY_VALUE_DELETE_KEY_TOOLTIP
        };
        let mut items = vec![
            (
                "keyvalue-add",
                "add",
                say(studio::KEY_VALUE_ADD_TOOLTIP, cx),
                gates.add,
                Self::add_key as fn(&mut Self, &mut Window, &mut Context<Self>),
            ),
            (
                "keyvalue-edit",
                "edit",
                say(studio::KEY_VALUE_EDIT_VALUE_LABEL, cx),
                gates.edit,
                Self::edit_value,
            ),
            (
                "keyvalue-delete",
                "trash",
                say(delete, cx),
                gates.delete,
                Self::delete_key,
            ),
        ];
        if object {
            let off = (!gates.download).then(|| say(studio::COMMON_WRITE_UNSUPPORTED_TOOLTIP, cx));
            items.push((
                "keyvalue-download",
                "cloud-download",
                say(studio::KEY_VALUE_DOWNLOAD_OBJECT_TOOLTIP, cx),
                off,
                Self::download,
            ));
        }
        items
            .into_iter()
            // An object is added by upload, which the browse list owns.
            .filter(|(id, ..)| !(object && *id == "keyvalue-add"))
            .map(|(id, icon, label, off, run)| {
                button(id, icon, off.clone().unwrap_or(label))
                    .disabled(off.is_some())
                    .on_press(Self::press(cx, run))
                    .into_any_element()
            })
            .collect()
    }

    /// Keys or fields loaded, and the last count.
    fn status_line(&self, cx: &App) -> String {
        let Some(page) = &self.shown else {
            return String::new();
        };
        let args = [("count", Arg::from(page.row_count as i64))];
        let mut line = say_with(studio::KEY_VALUE_STATUS_LOADED_STATUS, &args, cx);
        if let Some(count) = self.state.count {
            let total = count_float(&self.locale(cx), count.value);
            let args = [("total", Arg::from(total.as_str()))];
            let message = if count.exact {
                studio::KEY_VALUE_STATUS_TOTAL_STATUS
            } else {
                studio::KEY_VALUE_STATUS_TOTAL_APPROX_STATUS
            };
            line = format!("{line} · {}", say_with(message, &args, cx));
        }
        line
    }

    fn locale(&self, cx: &App) -> kira_i18n::format::Locale {
        kira_core::clock::Clock::locale(cx).clone()
    }

    pub(super) fn toolbar(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let paged = self
            .shown
            .as_ref()
            .is_none_or(|p| p.redis_type != RedisType::Object);
        // Redis pages are forward-only cursors; only a list offset steps back.
        let offset = self
            .shown
            .as_ref()
            .is_some_and(|p| p.position.strategy == Strategy::Offset);
        let status = self.status_line(cx);
        let status = mark("keyvalue-status", div().child(text(status)));
        let mut bar = row();
        if paged {
            bar = bar.child(
                button(
                    "keyvalue-prev",
                    "arrow-left",
                    say(common::ACTION_PREVIOUS_PAGE_LABEL, cx),
                )
                .disabled(self.page_index == 0 || !offset)
                .on_press(Self::press(cx, |view, _, cx| view.previous_page(cx))),
            );
        }
        bar = bar.child(status);
        if paged {
            let next = button(
                "keyvalue-next",
                "arrow-right",
                say(common::ACTION_NEXT_PAGE_LABEL, cx),
            )
            .disabled(!self.state.has_more)
            .on_press(Self::press(cx, |view, _, cx| view.next_page(cx)));
            bar = bar
                .child(next)
                .child(pager::separator())
                .child(pager::page_sizes(
                    "keyvalue-",
                    self.page_size,
                    Self::set_page_size,
                    cx,
                ))
                .child(pager::separator());
        }
        let count = button(
            "keyvalue-count",
            "symbol-number",
            say(studio::DOCUMENTS_COUNT_RUN_ARIA, cx),
        )
        .on_press(Self::press(cx, |view, _, cx| view.count(cx)));
        let search = button(
            "keyvalue-search",
            "search",
            say(studio::COMMON_SEARCH_PAGE_LABEL, cx),
        )
        .pressed(self.find.open)
        .shortcut(chord(ShortcutId::ViewFind, cx))
        .on_press(Self::press(cx, Self::toggle_find));
        bar = bar.child(count).child(pager::separator());
        for write in self.writes(cx) {
            bar = bar.child(write);
        }
        bar = bar.child(pager::separator()).child(search);
        mark("keyvalue-toolbar", bar).into_any_element()
    }
}
