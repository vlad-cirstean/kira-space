//! The History pane: the recorded responses of a request, one of which can be viewed.

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement as _,
    ParentElement as _, StatefulInteractiveElement as _, Styled as _, Subscription, Window, div,
    px,
};
use gpui_component::input::{InputEvent, InputState};
use kira_core::behaviour::query::matches_query;
use kira_core::clock::Clock;
use kira_core::dialogs::confirm::{Choice, Question, Tone};
use kira_core::text::t;
use kira_core::view::overlays::OverlayRegistry;
use kira_core::view::relative::RelativeTime;
use kira_i18n::format::join_sentences;
use kira_i18n::messages::catalog::{common, studio};
use kira_i18n::{Arg, Translator, format};
use kira_query::client::{self, CallError};
use kira_query::error::error_text;
use kira_studio::api::request::ResponsePane;
use kira_studio::environments::matrix::history_at;
use kira_ui::controls::{
    AlertVariant, ButtonSize, ButtonVariant, action_button, alert, empty_state,
};
use kira_ui::forms::{form_checkbox, search_field};
use kira_ui::mark::{mark, text};
use kira_ui::tokens::{colours, lengths};
use kira_wire::bridge::{
    RESPONSE_HISTORY_SERVICE_CLEAR, RESPONSE_HISTORY_SERVICE_DELETE, RESPONSE_HISTORY_SERVICE_GET,
    RESPONSE_HISTORY_SERVICE_LIST, ResponseHistoryIdArgs, ResponseHistoryScopeArgs,
};
use kira_wire::model::{ResponseHistoryEntry, ResponseHistorySnapshot};

use super::is_private;
use super::status::status_chip;
use super::view::HttpView;

/// The backend trims a scope to this many entries.
const PER_SCOPE_LIMIT: usize = 30;

pub(super) struct History {
    pub(super) entries: Vec<(ResponseHistoryEntry, Entity<RelativeTime>)>,
    /// The entry shown instead of the live response.
    pub(super) viewing: Option<ResponseHistorySnapshot>,
    /// The request and send the list was read for.
    read: Option<(String, u64)>,
    filter: Entity<InputState>,
    /// The entries ticked for a compare, at most two.
    selected: Vec<String>,
    error: Option<String>,
    _subscription: Subscription,
}

impl History {
    pub(super) fn new(window: &mut Window, cx: &mut Context<HttpView>) -> Self {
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
            selected: Vec::new(),
            error: None,
            _subscription: subscription,
        }
    }

    pub(super) fn viewing_id(&self) -> Option<&str> {
        self.viewing.as_ref().map(|s| s.entry.id.as_str())
    }
}

impl HttpView {
    fn scope_args(&self) -> ResponseHistoryScopeArgs {
        ResponseHistoryScopeArgs {
            item_id: self.state.item_id.clone().unwrap_or_default(),
            tab_id: self.tab_id.clone(),
        }
    }

    /// Reads the list once per request and send.
    pub(super) fn sync_history(&mut self, sends: u64, cx: &mut Context<Self>) {
        let want = (self.state.item_id.clone().unwrap_or_default(), sends);
        if self.response.history.read.as_ref() == Some(&want) {
            return;
        }
        self.response.history.read = Some(want);
        self.read_history(cx);
    }

    fn read_history(&mut self, cx: &mut Context<Self>) {
        let call = client::call(RESPONSE_HISTORY_SERVICE_LIST, (self.scope_args(),), cx);
        cx.spawn(async move |this, cx| {
            let answer = call.wait().await;
            this.update(cx, |view, cx| {
                match answer {
                    Ok(entries) => {
                        view.response.history.entries = entries
                            .into_iter()
                            .map(|e| {
                                let at = history_at(&e.sent_at);
                                (e, cx.new(|cx| RelativeTime::new(at, cx)))
                            })
                            .collect();
                        let history = &mut view.response.history;
                        let entries = &history.entries;
                        history
                            .selected
                            .retain(|id| entries.iter().any(|(e, _)| e.id == *id));
                    }
                    Err(error) => view.response.history.error = Some(error_text(&error)),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn view_entry(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        let call = client::call(
            RESPONSE_HISTORY_SERVICE_GET,
            (ResponseHistoryIdArgs { id },),
            cx,
        );
        cx.spawn(async move |this, cx| {
            let answer = call.wait().await;
            this.update(cx, |view, cx| {
                match answer {
                    Ok(snapshot) => {
                        view.response.history.viewing = Some(snapshot);
                        view.response.history.error = None;
                    }
                    Err(error) => view.response.history.error = Some(error_text(&error)),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        // Else nothing visibly happens.
        self.change(window, cx, |state| state.response_pane = ResponsePane::Body);
    }

    pub(super) fn back_to_latest(&mut self, cx: &mut Context<Self>) {
        self.response.history.viewing = None;
        cx.notify();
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
                let history = &mut self.response.history;
                if dropped.is_none_or(|id| history.viewing_id() == Some(id)) {
                    history.viewing = None;
                }
                self.read_history(cx);
            }
            Err(error) => {
                self.response.history.error = Some(error_text(&error));
                cx.notify();
            }
        }
    }

    fn delete_entry(&mut self, id: String, cx: &mut Context<Self>) {
        let args = ResponseHistoryIdArgs { id: id.clone() };
        let call = client::call(RESPONSE_HISTORY_SERVICE_DELETE, (args,), cx);
        cx.spawn(async move |this, cx| {
            let answer = call.wait().await;
            this.update(cx, |view, cx| view.history_written(answer, Some(&id), cx))
                .ok();
        })
        .detach();
    }

    fn ask_clear_history(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(dialog) =
            OverlayRegistry::of(window.window_handle().window_id(), cx).map(|o| o.confirm)
        else {
            return;
        };
        let body = t(cx, studio::HTTP_HISTORY_CLEAR_CONFIRM_BODY, &[]);
        let irreversible = t(cx, common::CONFIRM_IRREVERSIBLE_BODY, &[]);
        let question = Question {
            title: t(cx, studio::HTTP_HISTORY_CLEAR_CONFIRM_TITLE, &[]),
            message: join_sentences(&[&body, &irreversible]),
            confirm_label: t(cx, common::ACTION_CLEAR_LABEL, &[]),
            tone: Tone::Danger,
            secondary_label: String::new(),
            run: None,
        };
        let view = cx.weak_entity();
        dialog.update(cx, |dialog, cx| {
            dialog.ask(
                question,
                move |choice, cx| {
                    if choice != Choice::Confirm {
                        return;
                    }
                    view.update(cx, |view, cx| view.clear_history(cx)).ok();
                },
                cx,
            );
        });
    }

    fn clear_history(&mut self, cx: &mut Context<Self>) {
        let call = client::call(RESPONSE_HISTORY_SERVICE_CLEAR, (self.scope_args(),), cx);
        cx.spawn(async move |this, cx| {
            let answer = call.wait().await;
            this.update(cx, |view, cx| view.history_written(answer, None, cx))
                .ok();
        })
        .detach();
    }

    fn toggle_selected(&mut self, id: &str, on: bool, cx: &mut Context<Self>) {
        let selected = &mut self.response.history.selected;
        selected.retain(|s| s != id);
        if on && selected.len() < 2 {
            selected.push(id.to_owned());
        }
        cx.notify();
    }

    fn compare(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let [first, second] = self.response.history.selected.as_slice() {
            let ids = [first.clone(), second.clone()];
            super::compare::open_compare(&self.win_key, ids, window, cx);
        }
    }

    fn compare_button(&self, cx: &mut Context<Self>) -> AnyElement {
        let view = cx.weak_entity();
        action_button("http-history-compare")
            .icon("diff")
            .label(t(cx, studio::HTTP_HISTORY_COMPARE_LABEL, &[]))
            .variant(ButtonVariant::Toolbar)
            .size(ButtonSize::Kira)
            .disabled(self.response.history.selected.len() != 2)
            .on_press(move |window, cx| {
                view.update(cx, |view, cx| view.compare(window, cx)).ok();
            })
            .into_any_element()
    }

    fn row_check(&self, entry: &ResponseHistoryEntry, cx: &mut Context<Self>) -> AnyElement {
        let selected = &self.response.history.selected;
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

    pub(super) fn history_pane(&self, cx: &mut Context<Self>) -> AnyElement {
        let history = &self.response.history;
        let query = history.filter.read(cx).value().trim().to_owned();
        let count = t(
            cx,
            studio::HTTP_HISTORY_COUNT_STATUS,
            &[("count", Arg::from(history.entries.len() as i64))],
        );
        let view = cx.weak_entity();
        let clear = action_button("http-history-clear")
            .icon("clear-all")
            .label(t(cx, common::ACTION_CLEAR_HISTORY_LABEL, &[]))
            .variant(ButtonVariant::Toolbar)
            .size(ButtonSize::Kira)
            .disabled(history.entries.is_empty())
            .on_press(move |window, cx| {
                view.update(cx, |view, cx| view.ask_clear_history(window, cx))
                    .ok();
            });
        let bar = div()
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
            .child(self.compare_button(cx))
            .child(clear);
        let mut column = div().flex().flex_col().size_full().min_h_0().child(bar);
        if let Some(error) = history.error.clone() {
            column = column.child(mark(
                "http-history-error",
                div().child(alert(AlertVariant::Error).child(text(error))),
            ));
        }
        if history.entries.is_empty() {
            let mut hint = vec![t(
                cx,
                if is_private(&self.tab_id) {
                    studio::HTTP_HISTORY_INCOGNITO_DESCRIPTION
                } else {
                    studio::HTTP_HISTORY_RECORD_HINT_DESCRIPTION
                },
                &[],
            )];
            if !is_private(&self.tab_id) && self.state.item_id.is_none() {
                hint.push(t(cx, studio::HTTP_HISTORY_SCRATCH_HINT_DESCRIPTION, &[]));
            }
            let parts: Vec<&str> = hint.iter().map(String::as_str).collect();
            let empty = empty_state(t(cx, studio::HTTP_HISTORY_EMPTY, &[]))
                .icon("history")
                .description(join_sentences(&parts));
            column = column.child(mark("http-history-empty", div().child(empty)));
            return mark("http-history-list", column).into_any_element();
        }
        column = column.child(div().flex_none().p(px(lengths::S_2)).child(search_field(
            "http-history-filter",
            &history.filter,
            t(cx, studio::COMMON_FILTER_HISTORY_PLACEHOLDER, &[]),
            t(cx, common::ACTION_CLEAR_LABEL, &[]),
        )));
        let shown: Vec<_> = history
            .entries
            .iter()
            .filter(|(e, _)| {
                [
                    e.method.as_str(),
                    e.url.as_str(),
                    e.status_text.as_str(),
                    &e.status.to_string(),
                    e.environment.as_str(),
                ]
                .iter()
                .any(|field| matches_query(field, &query))
            })
            .collect();
        if shown.is_empty() {
            let empty = empty_state(t(cx, common::STATE_NO_MATCHES_EMPTY, &[])).icon("search");
            column = column.child(mark("http-history-filter-empty", div().child(empty)));
        }
        let translator = Translator::new(Clock::locale(cx).clone());
        let mut previous = "";
        let mut rows = Vec::new();
        for (entry, at) in shown {
            rows.push(self.history_row(entry, at, previous != entry.url, &translator, cx));
            previous = &entry.url;
        }
        column = column.child(
            div()
                .id("http-history-scroll")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .children(rows),
        );
        if history.entries.len() >= PER_SCOPE_LIMIT {
            let note = t(
                cx,
                studio::HTTP_HISTORY_CAP_NOTE_HINT,
                &[("limit", Arg::from(PER_SCOPE_LIMIT as i64))],
            );
            column = column.child(mark(
                "http-history-cap-note",
                div()
                    .flex_none()
                    .px(px(lengths::S_3))
                    .text_color(colours::FG_SUBTLE.hsla())
                    .child(text(note)),
            ));
        }
        mark("http-history-list", column).into_any_element()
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
        let status = format!("{} {}", entry.status, entry.status_text);
        let mut meta = div()
            .flex()
            .items_center()
            .gap(px(lengths::S_3))
            .child(self.row_check(entry, cx))
            .child(div().min_w(px(64.0)).child(at.clone()))
            .child(
                div()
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
                meta = meta.child(div().text_color(subtle).child(text(value)));
            }
        }
        let view = cx.weak_entity();
        let id = entry.id.clone();
        let delete = action_button("http-history-delete")
            .icon("trash")
            .variant(ButtonVariant::Toolbar)
            .size(ButtonSize::KiraIcon)
            .tooltip(kira_ui::overlay::tooltip_card(t(
                cx,
                common::ACTION_DELETE_LABEL,
                &[],
            )))
            .on_press(move |_, cx: &mut App| {
                cx.stop_propagation();
                view.update(cx, |view, cx| view.delete_entry(id.clone(), cx))
                    .ok();
            });
        meta = meta.child(div().flex_1()).child(delete);
        let mut row = div()
            .id(gpui::SharedString::from(format!("history-{}", entry.id)))
            .flex()
            .flex_col()
            .px(px(lengths::S_3))
            .py(px(lengths::S_1))
            .cursor_pointer()
            .child(meta);
        if self.response.history.viewing_id() == Some(entry.id.as_str()) {
            row = row.bg(colours::SELECT.hsla());
        }
        if show_url {
            row = row.child(
                div()
                    .truncate()
                    .text_color(subtle)
                    .child(text(entry.url.clone())),
            );
        }
        let view = cx.weak_entity();
        let id = entry.id.clone();
        row = row.on_click(move |_, window, cx| {
            view.update(cx, |view, cx| view.view_entry(id.clone(), window, cx))
                .ok();
        });
        let selected = self.response.history.viewing_id() == Some(entry.id.as_str());
        mark("http-history-row", row)
            .data("selected", if selected { "true" } else { "false" })
            .into_any_element()
    }
}
