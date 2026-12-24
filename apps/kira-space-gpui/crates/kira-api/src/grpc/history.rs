//! The History pane: the recorded calls of a request, one of which can be viewed.

use gpui::{
    AnyElement, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement as _,
    ParentElement as _, StatefulInteractiveElement as _, Styled as _, Subscription, Window, div,
    px,
};
use gpui_component::input::{InputEvent, InputState};
use kira_core::behaviour::query::matches_query;
use kira_core::text::t;
use kira_core::view::relative::RelativeTime;
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, studio};
use kira_query::client::{self, CallError};
use kira_query::error::error_text;
use kira_studio::environments::matrix::history_at;
use kira_ui::controls::{
    AlertVariant, ButtonSize, ButtonVariant, action_button, alert, empty_state,
};
use kira_ui::forms::search_field;
use kira_ui::mark::{mark, text};
use kira_ui::tokens::{colours, lengths};
use kira_wire::bridge::{
    GRPC_HISTORY_SERVICE_CLEAR, GRPC_HISTORY_SERVICE_DELETE, GRPC_HISTORY_SERVICE_GET,
    GRPC_HISTORY_SERVICE_LIST, GrpcHistoryIdArgs, GrpcHistoryScopeArgs,
};
use kira_wire::model::{GrpcCallHistoryEntry, GrpcCallSnapshot, SavedGrpcMetaRow};

use super::response::status_chip;
use super::view::GrpcView;
use crate::request::{ask_clear, cap_note, delete_button, is_private};

pub(super) struct History {
    pub(super) entries: Vec<(GrpcCallHistoryEntry, Entity<RelativeTime>)>,
    /// The call shown instead of the live one.
    pub(super) viewing: Option<GrpcCallSnapshot>,
    /// The request and recorded call count the list was read for.
    read: Option<(String, u64)>,
    filter: Entity<InputState>,
    error: Option<String>,
    _subscription: Subscription,
}

impl History {
    pub(super) fn new(window: &mut Window, cx: &mut Context<GrpcView>) -> Self {
        let filter = cx.new(|cx| {
            InputState::new(window, cx).placeholder(t(
                cx,
                studio::COMMON_FILTER_HISTORY_PLACEHOLDER,
                &[],
            ))
        });
        let subscription = cx.subscribe(&filter, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        });
        Self {
            entries: Vec::new(),
            viewing: None,
            read: None,
            filter,
            error: None,
            _subscription: subscription,
        }
    }

    fn viewing_id(&self) -> Option<&str> {
        self.viewing.as_ref().map(|s| s.entry.id.as_str())
    }
}

/// A recorded metadata list, as the response pane draws headers.
pub(super) fn pairs(rows: &[SavedGrpcMetaRow]) -> Vec<(String, String)> {
    rows.iter()
        .map(|r| (r.name.clone(), r.value.clone()))
        .collect()
}

impl GrpcView {
    fn scope_args(&self) -> GrpcHistoryScopeArgs {
        GrpcHistoryScopeArgs {
            item_id: self.state.item_id.clone().unwrap_or_default(),
            tab_id: self.tab_id.clone(),
        }
    }

    /// Reads the list once per request and recorded call.
    pub(super) fn sync_history(&mut self, cx: &mut Context<Self>) {
        let want = (
            self.state.item_id.clone().unwrap_or_default(),
            self.run.recorded,
        );
        if self.history.read.as_ref() == Some(&want) {
            return;
        }
        self.history.read = Some(want);
        self.read_history(cx);
    }

    fn read_history(&mut self, cx: &mut Context<Self>) {
        let call = client::call(GRPC_HISTORY_SERVICE_LIST, (self.scope_args(),), cx);
        cx.spawn(async move |this, cx| {
            let answer = call.wait().await;
            this.update(cx, |view, cx| {
                match answer {
                    Ok(entries) => {
                        view.history.entries = entries
                            .into_iter()
                            .map(|e| {
                                let at = history_at(&e.called_at);
                                (e, cx.new(|cx| RelativeTime::new(at, cx)))
                            })
                            .collect();
                    }
                    Err(error) => view.history.error = Some(error_text(&error)),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn view_entry(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        let call = client::call(GRPC_HISTORY_SERVICE_GET, (GrpcHistoryIdArgs { id },), cx);
        cx.spawn(async move |this, cx| {
            let answer = call.wait().await;
            this.update(cx, |view, cx| {
                match answer {
                    Ok(snapshot) => {
                        view.history.viewing = Some(snapshot);
                        view.history.error = None;
                    }
                    Err(error) => view.history.error = Some(error_text(&error)),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        // Else nothing visibly happens.
        self.show_messages(window, cx);
    }

    /// After a delete: reads the list again, and stops showing what `dropped` covers (all, when
    /// `None`).
    fn history_written(
        &mut self,
        answer: Result<(), CallError>,
        dropped: Option<&str>,
        cx: &mut Context<Self>,
    ) {
        match answer {
            Ok(()) => {
                if dropped.is_none_or(|id| self.history.viewing_id() == Some(id)) {
                    self.history.viewing = None;
                }
                self.read_history(cx);
            }
            Err(error) => {
                self.history.error = Some(error_text(&error));
                cx.notify();
            }
        }
    }

    fn delete_entry(&mut self, id: String, cx: &mut Context<Self>) {
        let args = GrpcHistoryIdArgs { id: id.clone() };
        let call = client::call(GRPC_HISTORY_SERVICE_DELETE, (args,), cx);
        cx.spawn(async move |this, cx| {
            let answer = call.wait().await;
            this.update(cx, |view, cx| view.history_written(answer, Some(&id), cx))
                .ok();
        })
        .detach();
    }

    fn clear_history(&mut self, cx: &mut Context<Self>) {
        let call = client::call(GRPC_HISTORY_SERVICE_CLEAR, (self.scope_args(),), cx);
        cx.spawn(async move |this, cx| {
            let answer = call.wait().await;
            this.update(cx, |view, cx| view.history_written(answer, None, cx))
                .ok();
        })
        .detach();
    }

    fn history_bar(&self, cx: &mut Context<Self>) -> AnyElement {
        let count = t(
            cx,
            studio::GRPC_HISTORY_COUNT_STATUS,
            &[("count", Arg::from(self.history.entries.len() as i64))],
        );
        let view = cx.weak_entity();
        let clear = action_button("grpc-history-clear")
            .icon("clear-all")
            .label(t(cx, common::ACTION_CLEAR_HISTORY_LABEL, &[]))
            .variant(ButtonVariant::Toolbar)
            .size(ButtonSize::Kira)
            .disabled(self.history.entries.is_empty())
            .on_press(move |window, cx| {
                let view = view.clone();
                ask_clear(
                    studio::GRPC_HISTORY_CLEAR_CONFIRM_TITLE,
                    studio::GRPC_HISTORY_CLEAR_CONFIRM_BODY,
                    move |cx| {
                        view.update(cx, |view, cx| view.clear_history(cx)).ok();
                    },
                    window,
                    cx,
                );
            });
        div()
            .flex()
            .flex_none()
            .items_center()
            .px(px(lengths::S_3))
            .child(
                div()
                    .flex_1()
                    .text_color(colours::FG_SUBTLE.hsla())
                    .child(text(count)),
            )
            .child(clear)
            .into_any_element()
    }

    pub(super) fn history_pane(&self, cx: &mut Context<Self>) -> AnyElement {
        let history = &self.history;
        let mut column = div()
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .child(self.history_bar(cx));
        if let Some(error) = history.error.clone() {
            column = column.child(mark(
                "grpc-history-error",
                div().child(alert(AlertVariant::Error).child(text(error))),
            ));
        }
        if history.entries.is_empty() {
            let title = if is_private(&self.tab_id) {
                studio::GRPC_HISTORY_INCOGNITO_EMPTY
            } else {
                studio::GRPC_HISTORY_EMPTY
            };
            let empty = empty_state(t(cx, title, &[])).icon("history");
            column = column.child(mark("grpc-history-empty", div().child(empty)));
            return mark("grpc-history-list", column).into_any_element();
        }
        column = column.child(div().flex_none().p(px(lengths::S_2)).child(search_field(
            "grpc-history-filter",
            &history.filter,
            t(cx, studio::COMMON_FILTER_HISTORY_PLACEHOLDER, &[]),
            t(cx, common::ACTION_CLEAR_LABEL, &[]),
        )));
        let query = history.filter.read(cx).value().trim().to_owned();
        let shown: Vec<_> = history
            .entries
            .iter()
            .filter(|(e, at)| {
                let when = at.read(cx).text(cx);
                [e.method.as_str(), e.code_name.as_str(), when.as_str()]
                    .iter()
                    .any(|field| matches_query(field, &query))
            })
            .collect();
        if shown.is_empty() {
            let empty = empty_state(t(cx, common::STATE_NO_MATCHES_EMPTY, &[])).icon("search");
            column = column.child(mark("grpc-history-filter-empty", div().child(empty)));
        }
        let rows: Vec<AnyElement> = shown
            .into_iter()
            .map(|(entry, at)| self.history_row(entry, at, cx))
            .collect();
        column = column.child(
            div()
                .id("grpc-history-scroll")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .children(rows),
        );
        column = column.children(cap_note(
            "grpc-history-cap-note",
            studio::GRPC_HISTORY_CAP_NOTE_HINT,
            history.entries.len(),
            cx,
        ));
        mark("grpc-history-list", column).into_any_element()
    }

    fn history_row(
        &self,
        entry: &GrpcCallHistoryEntry,
        at: &Entity<RelativeTime>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let view = cx.weak_entity();
        let id = entry.id.clone();
        let delete = delete_button(
            "grpc-history-delete",
            move |cx| {
                view.update(cx, |view, cx| view.delete_entry(id.clone(), cx))
                    .ok();
            },
            cx,
        );
        let selected = self.history.viewing_id() == Some(entry.id.as_str());
        let view = cx.weak_entity();
        let id = entry.id.clone();
        let mut row = div()
            .id(gpui::SharedString::from(format!(
                "grpc-history-{}",
                entry.id
            )))
            .flex()
            .items_center()
            .gap(px(lengths::S_3))
            .px(px(lengths::S_3))
            .py(px(lengths::S_1))
            .cursor_pointer()
            .child(status_chip(
                "grpc-history-status-chip",
                entry.code,
                &entry.code_name,
                cx,
            ))
            .child(div().min_w_0().truncate().child(text(entry.method.clone())))
            .child(div().flex_1())
            .child(at.clone())
            .child(delete)
            .on_click(move |_, window, cx| {
                view.update(cx, |view, cx| view.view_entry(id.clone(), window, cx))
                    .ok();
            });
        if selected {
            row = row.bg(colours::SELECT.hsla());
        }
        mark("grpc-history-row", row)
            .data("selected", if selected { "true" } else { "false" })
            .into_any_element()
    }
}
