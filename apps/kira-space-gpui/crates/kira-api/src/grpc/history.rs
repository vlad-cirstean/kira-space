//! The History pane: the recorded calls of a request, one of which can be viewed.

use gpui::{
    AnyElement, App, Context, Entity, InteractiveElement as _, ParentElement as _, Styled as _,
    Window, div, px,
};
use kira_core::behaviour::query::matches_query;
use kira_core::text::t;
use kira_core::view::relative::RelativeTime;
use kira_i18n::messages::catalog::studio;
use kira_query::client;
use kira_studio::api::grpc::ResponsePane;
use kira_ui::controls::{DATA_FONT, EmptyState, empty_state};
use kira_ui::mark::text;
use kira_ui::style::{KiraStyle as _, TextSize};
use kira_ui::tokens::{colours, lengths};
use kira_wire::bridge::{
    GRPC_HISTORY_SERVICE_CLEAR, GRPC_HISTORY_SERVICE_DELETE, GRPC_HISTORY_SERVICE_GET,
    GRPC_HISTORY_SERVICE_LIST, GrpcHistoryIdArgs, GrpcHistoryScopeArgs,
};
use kira_wire::model::{GrpcCallHistoryEntry, GrpcCallSnapshot, SavedGrpcMetaRow};

use super::response::status_chip;
use super::view::GrpcView;
use crate::request::{
    HistoryHost, HistoryIds, HistoryList, HistoryTexts, Recorded, RequestView as _, Snapshot,
    is_private,
};

pub(super) type History = HistoryList<GrpcCallHistoryEntry, GrpcCallSnapshot>;

/// A recorded metadata list, as the response pane draws headers.
pub(super) fn pairs(rows: &[SavedGrpcMetaRow]) -> Vec<(String, String)> {
    rows.iter()
        .map(|r| (r.name.clone(), r.value.clone()))
        .collect()
}

impl Recorded for GrpcCallHistoryEntry {
    fn id(&self) -> &str {
        &self.id
    }

    fn at(&self) -> &str {
        &self.called_at
    }
}

impl Snapshot for GrpcCallSnapshot {
    fn entry_id(&self) -> &str {
        &self.entry.id
    }
}

impl HistoryHost for GrpcView {
    type Entry = GrpcCallHistoryEntry;
    type Snapshot = GrpcCallSnapshot;

    const IDS: HistoryIds = HistoryIds {
        list: "grpc-history-list",
        clear: "grpc-history-clear",
        error: "grpc-history-error",
        empty: "grpc-history-empty",
        filter: "grpc-history-filter",
        filter_empty: "grpc-history-filter-empty",
        scroll: "grpc-history-scroll",
        cap_note: "grpc-history-cap-note",
        delete: "grpc-history-delete",
        row: "grpc-history-row",
        hint: "grpc-history-hint",
    };
    const TEXTS: HistoryTexts = HistoryTexts {
        count: studio::GRPC_HISTORY_COUNT_STATUS,
        clear_title: studio::GRPC_HISTORY_CLEAR_CONFIRM_TITLE,
        clear_body: studio::GRPC_HISTORY_CLEAR_CONFIRM_BODY,
        cap_note: studio::GRPC_HISTORY_CAP_NOTE_HINT,
        view: studio::GRPC_RESPONSE_VIEW_HISTORY_LABEL,
        empty: studio::GRPC_RESPONSE_EMPTY,
    };

    fn history(&self) -> &History {
        &self.history
    }

    fn history_mut(&mut self) -> &mut History {
        &mut self.history
    }

    fn list_call(
        &self,
        item_id: String,
        tab_id: String,
        cx: &App,
    ) -> client::Call<Vec<GrpcCallHistoryEntry>> {
        let args = GrpcHistoryScopeArgs { item_id, tab_id };
        client::call(GRPC_HISTORY_SERVICE_LIST, (args,), cx)
    }

    fn clear_call(&self, item_id: String, tab_id: String, cx: &App) -> client::Call<()> {
        let args = GrpcHistoryScopeArgs { item_id, tab_id };
        client::call(GRPC_HISTORY_SERVICE_CLEAR, (args,), cx)
    }

    fn get_call(id: String, cx: &App) -> client::Call<GrpcCallSnapshot> {
        client::call(GRPC_HISTORY_SERVICE_GET, (GrpcHistoryIdArgs { id },), cx)
    }

    fn delete_call(id: String, cx: &App) -> client::Call<()> {
        client::call(GRPC_HISTORY_SERVICE_DELETE, (GrpcHistoryIdArgs { id },), cx)
    }

    fn open_history_pane(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.change(window, cx, |state| {
            state.response_pane = ResponsePane::History
        });
    }

    fn reveal_viewed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_messages(window, cx);
    }

    fn matches(entry: &GrpcCallHistoryEntry, when: &str, query: &str) -> bool {
        [entry.method.as_str(), entry.code_name.as_str(), when]
            .iter()
            .any(|field| matches_query(field, query))
    }

    fn history_rows(
        &self,
        shown: Vec<&(GrpcCallHistoryEntry, Entity<RelativeTime>)>,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        shown
            .into_iter()
            .map(|(entry, at)| self.history_row(entry, at, cx))
            .collect()
    }

    fn history_empty(&self, cx: &App) -> EmptyState {
        let title = if is_private(self.tab_id()) {
            studio::GRPC_HISTORY_INCOGNITO_EMPTY
        } else {
            studio::GRPC_HISTORY_EMPTY
        };
        empty_state(t(cx, title, &[])).icon("history")
    }
}

impl GrpcView {
    fn history_row(
        &self,
        entry: &GrpcCallHistoryEntry,
        at: &Entity<RelativeTime>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let row = div()
            .id(gpui::SharedString::from(format!(
                "grpc-history-{}",
                entry.id
            )))
            .flex()
            .items_center()
            .gap(px(lengths::S_2))
            .pr(px(lengths::S_3))
            .py(px(lengths::S_2))
            .text_scale(TextSize::Sm)
            .child(status_chip(
                "grpc-history-status-chip",
                entry.code,
                &entry.code_name,
                cx,
            ))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .font_family(DATA_FONT)
                    .child(text(entry.method.clone())),
            )
            .child(
                div()
                    .flex_none()
                    .text_color(colours::FG_MUTED.hsla())
                    .child(at.clone()),
            )
            .child(div().flex_1())
            .child(self.entry_delete(&entry.id, cx));
        self.entry_row(&entry.id, row, cx)
    }
}
