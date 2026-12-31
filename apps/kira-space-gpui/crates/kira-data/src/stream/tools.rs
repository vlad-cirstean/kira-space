use gpui::prelude::*;
use gpui::{AnyElement, App, Context, div};
use kira_core::view::refresh::view_refresh_button;
use kira_i18n::Arg;
use kira_i18n::format::count_float;
use kira_i18n::messages::catalog::{common, studio};
use kira_studio::view_op::Status;
use kira_ui::Fit;
use kira_ui::Space;
use kira_ui::controls::tool_button;
use kira_ui::controls::{ActionButton, ButtonVariant, action_button, hint};
use kira_ui::forms::{field_error, form_input};
use kira_ui::overlay::tooltip::tipped;
use kira_ui::overlay::tooltip_card;
use kira_ui::panel::toolbar;
use kira_ui::row;
use kira_ui::{Separator, Width, separator};
use kira_ui::{mark, text};

use super::{StreamView, VISIBILITY};
use crate::paged::{PageHost as _, count_button, next_button, press, search_toggle, stop_button};
use crate::pager;
use crate::view::{counted, say, say_with};
use kira_core::view::run_state::run_state;

impl StreamView {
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
        let held = row(Space::S3)
            .child(div().child(hide))
            .child(field.fit(Fit::Wide(Width::W18)));
        let mut items = vec![tipped(
            "stream-poll-visibility-tip",
            "stream-poll-visibility-tip",
            say(studio::STREAM_HIDE_DURATION_DESCRIPTION, cx),
            div(),
            held,
        )];
        if !valid {
            let error = field_error("stream-poll-visibility-error", self.visibility_hint(cx));
            items.push(error.into_any_element());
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
            .on_press(press(cx, Self::poll))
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
            let view = cx.entity();
            let add = tool_button("stream-add-message", "add", tip)
                .disabled(stale)
                .bounds_into(self.compose_button.clone())
                .on_press_at(move |drawn, window, cx| {
                    view.update(cx, |view, cx| {
                        view.toggle_compose(drawn.bottom_left(), window, cx);
                    });
                });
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
            let delete = tool_button("stream-delete-message", "trash", tip)
                .disabled(!selected || stale || self.busy_writing())
                .on_press(press(cx, Self::delete_message));
            items.push(delete.into_any_element());
        }
        items
    }

    pub(super) fn toolbar(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let loading = self.state.status == Status::Loading;
        let batch = self.batch();
        let refresh = view_refresh_button("stream-refresh", cx)
            .disabled(batch)
            .on_press(press(cx, |view, _, cx| view.refresh(cx)));
        let stop = stop_button("stream-stop", loading, cx);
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
        let count = count_button("stream-count", count_label, failed.is_some(), false)
            .on_press(press(cx, |view, _, cx| view.count(cx)));
        let status = self.status_line(cx);
        let mut bar = toolbar()
            .child(refresh)
            .child(stop)
            .child(separator(Separator::Gap))
            .child(count)
            .child(mark("stream-status", hint(status)));
        if batch {
            if self.read_only(cx) {
                bar = bar.children(self.visibility_field(cx));
            }
            bar = bar.child(self.poll_button(cx));
        } else {
            let next = next_button(
                "stream-next",
                self.state.has_more,
                |view, _, cx| view.next_page(cx),
                cx,
            );
            bar = bar.child(next);
        }
        let search = search_toggle("stream-search-toggle", self.find.open, cx);
        let max = self.caps["maxPageSize"].as_i64();
        bar = bar
            .child(separator(Separator::Gap))
            .child(pager::page_sizes_up_to(
                "stream-",
                self.page_size,
                max,
                Self::set_page_size,
                cx,
            ))
            .child(separator(Separator::Gap))
            .children(self.write_buttons(cx))
            .child(search)
            .child(run_state(
                &self.tab_id,
                &self.chrome.tr,
                &mut self.chrome.tick,
                cx,
            ));
        mark("stream-toolbar", bar).into_any_element()
    }
}
