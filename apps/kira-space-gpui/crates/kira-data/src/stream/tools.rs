use gpui::prelude::*;
use gpui::{AnyElement, App, Context, SharedString, Window, div, px};
use kira_core::shortcuts::{ShortcutId, chord};
use kira_i18n::Arg;
use kira_i18n::format::count_float;
use kira_i18n::messages::catalog::{common, studio};
use kira_studio::view_op::Status;
use kira_ui::controls::{ActionButton, ButtonVariant, Tone, action_button};
use kira_ui::forms::form_input;
use kira_ui::overlay::tooltip_card;
use kira_ui::{mark, text};

use super::{StreamView, VISIBILITY};
use crate::pager;
use crate::run_state::run_state;
use crate::view::{counted, say, say_with};

fn button(id: &'static str, icon: &'static str, label: SharedString) -> ActionButton {
    action_button(id)
        .icon(icon)
        .variant(ButtonVariant::Toolbar)
        .tooltip(tooltip_card(label))
}

impl StreamView {
    pub(super) fn press(
        cx: &mut Context<Self>,
        run: fn(&mut Self, &mut Window, &mut Context<Self>),
    ) -> impl Fn(&mut Window, &mut App) + 'static {
        let view = cx.entity();
        move |window, cx| view.update(cx, |view, cx| run(view, window, cx))
    }

    /// Messages on this page, and the last count.
    fn status_line(&self, cx: &App) -> String {
        let rows = self.shown.as_ref().map_or(0, |p| p.row_count);
        let mut line = counted(studio::STREAM_ROWS_ON_PAGE_STATUS, rows as i64, cx).to_string();
        if let Some(count) = self.state.count {
            let total = count_float(kira_core::clock::Clock::locale(cx), count.value);
            let approx = if count.exact { "" } else { "~" };
            let args = [
                ("approx", Arg::from(approx)),
                ("total", Arg::from(total.as_str())),
            ];
            let total = say_with(studio::STREAM_TOTAL_STATUS, &args, cx);
            line = format!("{line} · {total}");
        }
        line
    }

    pub(super) fn visibility_hint(&self, cx: &App) -> String {
        let args = [
            ("min", Arg::from(*VISIBILITY.start())),
            ("max", Arg::from(*VISIBILITY.end())),
        ];
        say_with(studio::STREAM_VISIBILITY_RANGE_HINT, &args, cx)
    }

    /// The hide time of a read-only queue poll.
    fn visibility_field(&self, cx: &App) -> Vec<AnyElement> {
        let valid = self.typed_visibility(cx).is_some();
        let hide = text(say(common::ACTION_HIDE_LABEL, cx));
        let field = form_input("stream-poll-visibility", &self.visibility_input).invalid(!valid);
        let mut items = vec![
            div().child(hide).into_any_element(),
            div().w(px(72.0)).child(field).into_any_element(),
        ];
        if !valid {
            let error = div()
                .text_color(kira_ui::tokens::colours::ERROR.hsla())
                .child(text(self.visibility_hint(cx)));
            items.push(mark("stream-poll-visibility-error", error).into_any_element());
        }
        items
    }

    fn poll_button(&self, cx: &mut Context<Self>) -> ActionButton {
        let blocked = self.poll_blocked(cx);
        let tip = if blocked {
            self.visibility_hint(cx).into()
        } else {
            say(studio::STREAM_POLL_TOOLTIP, cx)
        };
        action_button("stream-poll")
            .icon("arrow-swap")
            .label(say(studio::STREAM_POLL_LABEL, cx))
            .variant(ButtonVariant::DialogPrimary)
            .tooltip(tooltip_card(tip))
            .disabled(blocked)
            .on_press(Self::press(cx, Self::poll))
    }

    fn write_buttons(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let stale = self.stale(cx);
        let lost = stale.then(|| say(studio::COMMON_CONNECTION_LOST_TOOLTIP, cx));
        let mut items = Vec::new();
        if self.can("canInsert", cx) {
            let label = if self.batch() {
                studio::STREAM_SEND_LABEL
            } else {
                studio::STREAM_PRODUCE_LABEL
            };
            let tip = lost.clone().unwrap_or_else(|| say(label, cx));
            let add = button("stream-add-message", "add", tip)
                .disabled(stale)
                .on_press(Self::press(cx, Self::toggle_compose));
            items.push(add.into_any_element());
        }
        if self.can("canDelete", cx) {
            let selected = self.selected.is_some();
            let label = if selected {
                studio::STREAM_DELETE_SELECTED_TOOLTIP
            } else {
                studio::STREAM_SELECT_FIRST_TOOLTIP
            };
            let tip = lost.unwrap_or_else(|| say(label, cx));
            let delete = button("stream-delete-message", "trash", tip)
                .disabled(!selected || stale || self.writing)
                .on_press(Self::press(cx, Self::delete_message));
            items.push(delete.into_any_element());
        }
        items
    }

    pub(super) fn toolbar(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let loading = self.state.status == Status::Loading;
        let batch = self.batch();
        let refresh = button(
            "stream-refresh",
            "refresh",
            say(common::ACTION_REFRESH_LABEL, cx),
        )
        .shortcut(chord(ShortcutId::ViewRefresh, cx))
        .disabled(batch)
        .on_press(Self::press(cx, |view, _, cx| view.refresh(cx)));
        let mut stop = button(
            "stream-stop",
            "debug-stop",
            say(common::ACTION_STOP_LABEL, cx),
        )
        .disabled(!loading)
        .on_press(Self::press(cx, |view, _, cx| view.stop(cx)));
        if loading {
            stop = stop.tone(Tone::Error);
        }
        let failed = self.state.count_error.as_ref().map(ToString::to_string);
        let count_label = match &failed {
            Some(error) => say_with(
                studio::COMMON_COUNT_FAILED_TOOLTIP,
                &[("error", error.as_str().into())],
                cx,
            )
            .into(),
            None => say(studio::STREAM_COUNT_LABEL, cx),
        };
        let mut count = button("stream-count", "symbol-number", count_label)
            .on_press(Self::press(cx, |view, _, cx| view.count(cx)));
        if failed.is_some() {
            count = count.tone(Tone::Error);
        }
        let status = self.status_line(cx);
        let mut bar = div()
            .flex_none()
            .flex()
            .items_center()
            .gap_1()
            .px_2()
            .h(px(30.0))
            .child(refresh)
            .child(stop)
            .child(pager::separator())
            .child(count)
            .child(mark("stream-status", div().child(text(status))));
        if batch {
            if self.read_only(cx) {
                bar = bar.children(self.visibility_field(cx));
            }
            bar = bar.child(self.poll_button(cx));
        } else {
            let next = button(
                "stream-next",
                "arrow-right",
                say(common::ACTION_NEXT_PAGE_LABEL, cx),
            )
            .disabled(!self.state.has_more)
            .on_press(Self::press(cx, |view, _, cx| view.next_page(cx)));
            bar = bar.child(next);
        }
        bar = bar.children(self.write_buttons(cx));
        let search = button(
            "stream-search-toggle",
            "search",
            say(studio::COMMON_SEARCH_PAGE_LABEL, cx),
        )
        .pressed(self.find.open)
        .shortcut(chord(ShortcutId::ViewFind, cx))
        .on_press(Self::press(cx, Self::toggle_find));
        let max = self.caps["maxPageSize"].as_i64();
        bar = bar
            .child(pager::separator())
            .child(pager::page_sizes_up_to(
                "stream-",
                self.page_size,
                max,
                Self::set_page_size,
                cx,
            ))
            .child(pager::separator())
            .child(search)
            .child(run_state(&self.tab_id, &self.tr, &mut self.tick, cx));
        mark("stream-toolbar", bar).into_any_element()
    }
}
