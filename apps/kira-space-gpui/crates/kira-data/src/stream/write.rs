//! Produce or send a message, and delete one from a queue.

use gpui::prelude::*;
use gpui::{
    AnyElement, App, Context, Entity, FocusHandle, Pixels, Point, SharedString, Subscription,
    Window,
};
use gpui_component::input::{InputEvent, InputState, TextareaState};
use kira_core::behaviour::action::AsyncAction;
use kira_core::dialogs::confirm::{Question, Tone, irreversible};
use kira_core::view::confirm::ask_view;
use kira_core::view::dialog_host::{popover_footer, primary_button};
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, studio};
use kira_studio::committed;
use kira_studio::data;
use kira_studio::engine::EngineError;
use kira_ui::forms::{field, field_error, form_input, form_textarea, pair_wrapping};
use kira_ui::overlay::{Draft, point_popover};
use kira_ui::text;
use kira_wire::RowValues;
use kira_wire::model::MutationRowOp;

use super::StreamView;
use crate::paged::PageHost as _;
use crate::view::{self, row_values, say, say_with};

const HEADERS_EXAMPLE: &str = r#"{"source": "manual"}"#;

/// The open compose popover. A queue message has no key.
pub(super) struct Compose {
    at: Point<Pixels>,
    key: Option<Entity<InputState>>,
    body: Entity<TextareaState>,
    headers: Entity<TextareaState>,
    error: Option<String>,
    /// Sent and not answered.
    in_flight: bool,
    _subscriptions: Vec<Subscription>,
}

impl Compose {
    /// Where the keyboard goes at an opening: the key, else the body.
    fn first_field(&self, cx: &App) -> FocusHandle {
        let state = match &self.key {
            Some(key) => key.read(cx).presentation(),
            None => self.body.read(cx).presentation(),
        };
        state.focus_handle().clone()
    }
}

impl StreamView {
    /// Whether the connection takes this write; a read-only one shows no control for it.
    pub(super) fn can(&self, capability: &str, cx: &mut App) -> bool {
        self.caps[capability] == true && !self.read_only(cx)
    }

    pub(super) fn toggle_compose(
        &mut self,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.compose.is_some() {
            self.close_compose(cx);
            return;
        }
        if let Some(mut kept) = self.kept_compose.take() {
            kept.at = at;
            let focus = kept.first_field(cx);
            window.focus(&focus, cx);
            self.compose = Some(kept);
            cx.notify();
            return;
        }
        let none = say(common::STATE_NONE_OPTION, cx);
        let key =
            (!self.batch()).then(|| cx.new(|cx| InputState::new(window, cx).placeholder(none)));
        let example = say(studio::STREAM_COMPOSE_BODY_PLACEHOLDER, cx);
        let body = cx.new(|cx| TextareaState::new(window, cx).placeholder(example));
        let headers = cx.new(|cx| TextareaState::new(window, cx).placeholder(HEADERS_EXAMPLE));
        let subscriptions = vec![cx.subscribe(&body, |_, _, _: &InputEvent, cx| cx.notify())];
        if let Some(key) = &key {
            key.update(cx, |key, cx| key.focus(window, cx));
        } else {
            body.update(cx, |body, cx| body.focus(window, cx));
        }
        self.compose = Some(Compose {
            at,
            key,
            body,
            headers,
            error: None,
            in_flight: false,
            _subscriptions: subscriptions,
        });
        cx.notify();
    }

    /// Closes the popover. The text is kept for the next opening; a message on its way out is set
    /// aside, so the next opening starts a new one.
    fn close_compose(&mut self, cx: &mut Context<Self>) {
        match self.compose.take() {
            Some(compose) if compose.in_flight => self.sent_compose = Some(compose),
            Some(compose) => self.kept_compose = Some(compose),
            None => {}
        }
        cx.notify();
    }

    fn can_send(&self, cx: &mut App) -> bool {
        let written = self
            .compose
            .as_ref()
            .is_some_and(|c| !c.body.read(cx).value().trim().is_empty());
        written && !self.writing.pending() && !self.stale(cx)
    }

    fn send(&mut self, cx: &mut Context<Self>) {
        if !self.can_send(cx) {
            return;
        }
        let Some(compose) = &mut self.compose else {
            return;
        };
        compose.error = None;
        let filled = |value: SharedString| (!value.trim().is_empty()).then(|| value.to_string());
        let body = compose.body.read(cx).value().to_string();
        let mut values = Vec::new();
        if let Some(key) = &compose.key {
            values.push(("$key".to_owned(), filled(key.read(cx).value())));
        }
        values.push(("$body".to_owned(), Some(body)));
        if let Some(headers) = filled(compose.headers.read(cx).value()) {
            values.push(("$headers".to_owned(), Some(headers)));
        }
        let op = MutationRowOp {
            kind: "insert".to_owned(),
            values: Some(RowValues(values.into_iter().collect())),
            ..MutationRowOp::default()
        };
        compose.in_flight = true;
        // The form may be closed and opened again before the answer.
        let form = compose.body.entity_id();
        self.commit(
            op,
            |view| &mut view.writing,
            cx,
            move |view, sent, _| {
                let is_form = |c: &Compose| c.body.entity_id() == form;
                match sent {
                    Ok(()) => {
                        view.compose.take_if(|c| is_form(c));
                        view.sent_compose.take_if(|c| is_form(c));
                    }
                    Err(error) => match &mut view.compose {
                        Some(compose) if is_form(compose) => {
                            compose.in_flight = false;
                            compose.error = Some(error.message);
                        }
                        other => {
                            // A refused message comes back unless a newer one was typed.
                            let back = view.sent_compose.take_if(|c| is_form(c));
                            if other.is_none() && view.kept_compose.is_none() {
                                view.kept_compose = back.map(|mut compose| {
                                    compose.in_flight = false;
                                    compose.error = Some(error.message.clone());
                                    compose
                                });
                            }
                            view.action_error = Some(error.message);
                        }
                    },
                }
            },
        );
    }

    /// Commits `op` under `select`'s action, then `then` gets the outcome. A write that landed
    /// reads the stream again.
    fn commit(
        &mut self,
        op: MutationRowOp,
        select: fn(&mut Self) -> &mut AsyncAction,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, Result<(), EngineError>, &mut Context<Self>) + 'static,
    ) {
        let (tab_id, connection_id) = (self.tab_id.clone(), self.connection_id.clone());
        let (path, by) = (self.path.clone(), cx.entity_id());
        select(self).run(
            cx,
            select,
            |cx| {
                let ops = std::slice::from_ref(&op);
                committed::mutate(by, &tab_id, &connection_id, &path, ops, None, cx)
            },
            move |reply, view, cx| {
                let landed = reply.is_ok();
                then(view, reply.map(drop), cx);
                if landed {
                    view.after_write(cx);
                }
            },
        );
    }

    /// Not the user polling: a queue drops the page it showed and waits for the next poll.
    fn after_write(&mut self, cx: &mut Context<Self>) {
        if !self.batch() {
            self.fetch(cx);
            return;
        }
        data::invalidate(&self.connection_id, &self.path, None, cx).detach();
        self.drop_page();
    }

    /// Another view wrote to this topic or queue. A queue drops what it showed and never polls; a
    /// poll still out is left to answer, as its messages are hidden from the queue either way.
    pub(super) fn committed_elsewhere(&mut self, cx: &mut Context<Self>) {
        let due = if self.batch() {
            self.state.op_id.is_none()
        } else {
            self.shown.is_some() && view::connected(&self.connection_id, cx)
        };
        if due {
            self.after_write(cx);
            cx.notify();
        }
    }

    /// The message a delete would remove.
    pub(super) fn selected_id(&self) -> Option<String> {
        let page = self.shown.as_ref()?;
        let row = self.selected.filter(|&row| row < page.row_count)?;
        (!page.keys.is_null(row)).then(|| page.keys.text(row).into_owned())
    }

    pub(super) fn delete_message(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.selected_id() else {
            return;
        };
        let body = say_with(
            studio::STREAM_DELETE_CONFIRM_BODY,
            &[("id", Arg::from(id.as_str()))],
            cx,
        );
        let question = Question::delete(
            say(studio::STREAM_DELETE_CONFIRM_TITLE, cx).to_string(),
            irreversible(&body, cx),
            cx,
        );
        ask_view(question, window, cx, move |view, _, cx| {
            if view.stale(cx) {
                let lost = say(studio::COMMON_CONNECTION_LOST_ERROR, cx);
                view.action_error = Some(lost.to_string());
                cx.notify();
                return;
            }
            let op = MutationRowOp {
                kind: "delete".to_owned(),
                key: Some(row_values(&[("messageId", &id)])),
                ..MutationRowOp::default()
            };
            view.commit(
                op,
                |view| &mut view.removing,
                cx,
                |view, deleted, _| {
                    view.action_error = deleted.err().map(|e| e.message);
                },
            );
        });
    }

    pub(super) fn compose_popover(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let compose = self.compose.as_ref()?;
        if self.stale(cx) {
            return None;
        }
        let view = cx.entity();
        let (close, cancel) = (view.clone(), view.clone());
        let (title, action) = if compose.key.is_some() {
            (
                studio::STREAM_PRODUCE_LABEL,
                studio::STREAM_PRODUCE_ACTION_LABEL,
            )
        } else {
            (studio::STREAM_SEND_LABEL, common::ACTION_SEND_LABEL)
        };
        let mut popover = point_popover("stream-add-message-panel", compose.at)
            .initial_focus(&compose.first_field(cx))
            .toggle(self.compose_button.clone())
            .draft(Draft::Kept)
            .on_close(move |_, cx| close.update(cx, Self::close_compose))
            .child(text(say(title, cx)));
        if let Some(key) = &compose.key {
            popover = popover.child(
                field(say(studio::STREAM_COMPOSE_KEY_LABEL, cx)).child(
                    form_input("stream-add-message-key", key)
                        .label(say(studio::STREAM_COMPOSE_KEY_LABEL, cx)),
                ),
            );
        }
        popover = popover
            .child(
                field(say(common::BODY_LABEL, cx)).child(pair_wrapping(
                    &compose.body,
                    form_textarea("stream-add-message-body", &compose.body)
                        .label(say(common::BODY_LABEL, cx)),
                )),
            )
            .child(
                field(say(studio::STREAM_COMPOSE_HEADERS_LABEL, cx)).child(pair_wrapping(
                    &compose.headers,
                    form_textarea("stream-add-message-headers", &compose.headers)
                        .label(say(studio::STREAM_COMPOSE_HEADERS_LABEL, cx)),
                )),
            );
        if let Some(error) = &compose.error {
            popover = popover.child(field_error("stream-add-message-error", error.clone()));
        }
        let action = primary_button("stream-add-message-submit", say(action, cx), Tone::Primary)
            .disabled(!self.can_send(cx))
            .on_press(move |_, cx| view.update(cx, Self::send));
        let buttons = popover_footer(
            "stream-add-message-cancel",
            action,
            move |_, cx| cancel.update(cx, Self::close_compose),
            cx,
        );
        Some(popover.child(buttons).into_any_element())
    }
}
