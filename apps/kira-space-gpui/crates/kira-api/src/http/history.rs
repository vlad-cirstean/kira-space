//! The History pane: the recorded responses of a request, one of which can be viewed.

use gpui::{
    AnyElement, App, Context, Entity, InteractiveElement as _, IntoElement as _,
    ParentElement as _, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};
use kira_core::behaviour::query::matches_query;
use kira_core::clock::Clock;
use kira_core::text::t;
use kira_core::view::relative::RelativeTime;
use kira_i18n::format::join_sentences;
use kira_i18n::messages::catalog::{common, studio};
use kira_i18n::{Arg, Translator, format};
use kira_query::client;
use kira_studio::api::request::ResponsePane;
use kira_ui::controls::{ButtonSize, ButtonVariant, EmptyState, action_button, empty_state};
use kira_ui::forms::form_checkbox;
use kira_ui::mark::text;
use kira_ui::style::{KiraStyle as _, TextSize};
use kira_ui::tokens::{colours, lengths};
use kira_wire::bridge::{
    RESPONSE_HISTORY_SERVICE_CLEAR, RESPONSE_HISTORY_SERVICE_DELETE, RESPONSE_HISTORY_SERVICE_GET,
    RESPONSE_HISTORY_SERVICE_LIST, ResponseHistoryIdArgs, ResponseHistoryScopeArgs,
};
use kira_wire::model::{ResponseHistoryEntry, ResponseHistorySnapshot};

use super::status::status_chip;
use super::view::HttpView;
use crate::request::{
    HistoryHost, HistoryIds, HistoryList, HistoryTexts, Recorded, RequestView as _, Snapshot,
    chip_box, is_private,
};

pub(super) type History = HistoryList<ResponseHistoryEntry, ResponseHistorySnapshot>;

impl Recorded for ResponseHistoryEntry {
    fn id(&self) -> &str {
        &self.id
    }

    fn at(&self) -> &str {
        &self.sent_at
    }
}

impl Snapshot for ResponseHistorySnapshot {
    fn entry_id(&self) -> &str {
        &self.entry.id
    }
}

impl HistoryHost for HttpView {
    type Entry = ResponseHistoryEntry;
    type Snapshot = ResponseHistorySnapshot;

    const IDS: HistoryIds = HistoryIds {
        list: "http-history-list",
        clear: "http-history-clear",
        error: "http-history-error",
        empty: "http-history-empty",
        filter: "http-history-filter",
        filter_empty: "http-history-filter-empty",
        scroll: "http-history-scroll",
        cap_note: "http-history-cap-note",
        delete: "http-history-delete",
        row: "http-history-row",
        hint: "http-history-hint",
    };
    const TEXTS: HistoryTexts = HistoryTexts {
        count: studio::HTTP_HISTORY_COUNT_STATUS,
        clear_title: studio::HTTP_HISTORY_CLEAR_CONFIRM_TITLE,
        clear_body: studio::HTTP_HISTORY_CLEAR_CONFIRM_BODY,
        cap_note: studio::HTTP_HISTORY_CAP_NOTE_HINT,
        view: studio::HTTP_RESPONSE_VIEW_HISTORY_LABEL,
        empty: studio::COMMON_RESPONSE_EMPTY_EMPTY,
    };

    fn history(&self) -> &History {
        &self.response.history
    }

    fn history_mut(&mut self) -> &mut History {
        &mut self.response.history
    }

    fn list_call(
        &self,
        item_id: String,
        tab_id: String,
        cx: &App,
    ) -> client::Call<Vec<ResponseHistoryEntry>> {
        let args = ResponseHistoryScopeArgs { item_id, tab_id };
        client::call(RESPONSE_HISTORY_SERVICE_LIST, (args,), cx)
    }

    fn clear_call(&self, item_id: String, tab_id: String, cx: &App) -> client::Call<()> {
        let args = ResponseHistoryScopeArgs { item_id, tab_id };
        client::call(RESPONSE_HISTORY_SERVICE_CLEAR, (args,), cx)
    }

    fn get_call(id: String, cx: &App) -> client::Call<ResponseHistorySnapshot> {
        let args = ResponseHistoryIdArgs { id };
        client::call(RESPONSE_HISTORY_SERVICE_GET, (args,), cx)
    }

    fn delete_call(id: String, cx: &App) -> client::Call<()> {
        let args = ResponseHistoryIdArgs { id };
        client::call(RESPONSE_HISTORY_SERVICE_DELETE, (args,), cx)
    }

    fn reveal_viewed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.change(window, cx, |state| state.response_pane = ResponsePane::Body);
    }

    fn open_history_pane(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.change(window, cx, |state| {
            state.response_pane = ResponsePane::History
        });
    }

    fn entries_read(&mut self) {
        let entries = &self.response.history.entries;
        self.response
            .ticked
            .retain(|id| entries.iter().any(|(e, _)| e.id == *id));
    }

    fn matches(entry: &ResponseHistoryEntry, _when: &str, query: &str) -> bool {
        [
            entry.method.as_str(),
            entry.url.as_str(),
            entry.status_text.as_str(),
            &entry.status.to_string(),
            entry.environment.as_str(),
        ]
        .iter()
        .any(|field| matches_query(field, query))
    }

    fn history_rows(
        &self,
        shown: Vec<&(ResponseHistoryEntry, Entity<RelativeTime>)>,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let translator = Translator::new(Clock::locale(cx).clone());
        let mut previous = "";
        let mut rows = Vec::new();
        for (entry, at) in shown {
            rows.push(self.history_row(entry, at, previous != entry.url, &translator, cx));
            previous = &entry.url;
        }
        rows
    }

    fn history_empty(&self, cx: &App) -> EmptyState {
        let private = is_private(self.tab_id());
        let mut hint = vec![t(
            cx,
            if private {
                studio::HTTP_HISTORY_INCOGNITO_DESCRIPTION
            } else {
                studio::HTTP_HISTORY_RECORD_HINT_DESCRIPTION
            },
            &[],
        )];
        if !private && self.core.state.item_id.is_none() {
            hint.push(t(cx, studio::HTTP_HISTORY_SCRATCH_HINT_DESCRIPTION, &[]));
        }
        let parts: Vec<&str> = hint.iter().map(String::as_str).collect();
        empty_state(t(cx, studio::HTTP_HISTORY_EMPTY, &[]))
            .icon("history")
            .description(join_sentences(&parts))
    }

    fn history_bar_extra(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        Some(self.compare_button(cx))
    }
}

impl HttpView {
    fn toggle_selected(&mut self, id: &str, on: bool, cx: &mut Context<Self>) {
        let selected = &mut self.response.ticked;
        selected.retain(|s| s != id);
        if on && selected.len() < 2 {
            selected.push(id.to_owned());
        }
        cx.notify();
    }

    fn compare(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let [first, second] = self.response.ticked.as_slice() {
            let ids = [first.clone(), second.clone()];
            super::compare::open_compare(&self.core.win_key, ids, window, cx);
        }
    }

    fn compare_button(&self, cx: &mut Context<Self>) -> AnyElement {
        let view = cx.weak_entity();
        action_button("http-history-compare")
            .icon("diff")
            .label(t(cx, studio::HTTP_HISTORY_COMPARE_LABEL, &[]))
            .variant(ButtonVariant::Toolbar)
            .size(ButtonSize::Kira)
            .disabled(self.response.ticked.len() != 2)
            .on_press(move |window, cx| {
                view.update(cx, |view, cx| view.compare(window, cx)).ok();
            })
            .into_any_element()
    }

    fn row_check(&self, entry: &ResponseHistoryEntry, cx: &mut Context<Self>) -> AnyElement {
        let selected = &self.response.ticked;
        let on = selected.contains(&entry.id);
        let args = [(
            "name",
            Arg::from(format!("{} {}", entry.method, entry.sent_at)),
        )];
        let view = cx.weak_entity();
        let id = entry.id.clone();
        let check = form_checkbox(
            "http-history-checkbox",
            t(cx, common::ACTION_SELECT_ITEM_ARIA, &args),
        )
        .bare()
        .checked(on)
        .disabled(!on && selected.len() >= 2)
        .on_change(move |on, _, cx| {
            view.update(cx, |view, cx| view.toggle_selected(&id, on, cx))
                .ok();
        });
        // A tick is no pick of the row.
        div()
            .id(gpui::SharedString::from(format!(
                "history-check-{}",
                entry.id
            )))
            .flex_none()
            .on_click(|_, _, cx| cx.stop_propagation())
            .child(check)
            .into_any_element()
    }

    fn history_row(
        &self,
        entry: &ResponseHistoryEntry,
        at: &Entity<RelativeTime>,
        show_url: bool,
        translator: &Translator,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let subtle = colours::FG_SUBTLE.hsla();
        let muted = colours::FG_MUTED.hsla();
        let status = format!("{} {}", entry.status, entry.status_text);
        let mut meta = div()
            .flex()
            .items_center()
            .gap(px(lengths::S_2))
            .child(div().min_w(px(64.0)).text_color(muted).child(at.clone()))
            .child(
                chip_box()
                    .text_color(crate::row::method_colour(&entry.method).hsla())
                    .child(text(entry.method.clone())),
            )
            .child(status_chip(
                "http-history-status-chip",
                entry.status,
                status,
                cx,
            ));
        for value in [
            format::duration(translator, entry.elapsed_ms as f64),
            format::bytes(entry.body_bytes as f64),
            entry.environment.clone(),
        ] {
            if !value.is_empty() {
                meta = meta.child(div().text_color(muted).child(text(value)));
            }
        }
        meta = meta
            .child(div().flex_1())
            .child(self.entry_delete(&entry.id, cx));
        let mut row = div()
            .id(gpui::SharedString::from(format!("history-{}", entry.id)))
            .flex()
            .items_start()
            .gap(px(lengths::S_2))
            .pr(px(lengths::S_3))
            .py(px(lengths::S_2))
            .text_scale(TextSize::Sm);
        let mut lines = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .gap(px(lengths::S_1))
            .child(meta);
        if show_url {
            lines = lines.child(
                div()
                    .truncate()
                    .text_color(subtle)
                    .child(text(entry.url.clone())),
            );
        }
        row = row.child(self.row_check(entry, cx)).child(lines);
        self.entry_row(&entry.id, row, cx)
    }
}
