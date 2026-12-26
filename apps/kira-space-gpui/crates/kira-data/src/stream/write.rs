//! Produce or send a message, and delete one from a queue.

use gpui::prelude::*;
use gpui::{
    AnyElement, App, Context, Entity, Pixels, Point, SharedString, Subscription, Window, div,
};
use gpui_component::input::{InputEvent, InputState, TextareaState};
use kira_core::behaviour::action::AsyncAction;
use kira_core::dialogs::confirm::{Question, Tone};
use kira_core::view::confirm::ask_view;
use kira_core::view::dialog_host::primary_button;
use kira_i18n::Arg;
use kira_i18n::format::join_sentences;
use kira_i18n::messages::catalog::{common, studio};
use kira_studio::committed;
use kira_studio::data;
use kira_studio::engine::EngineError;
use kira_ui::Space;
use kira_ui::controls::{ButtonSize, ButtonVariant, action_button};
use kira_ui::forms::{field, field_error, form_input, form_textarea, pair_wrapping};
use kira_ui::overlay::point_popover;
use kira_ui::style::KiraStyle as _;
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
    _subscriptions: Vec<Subscription>,
}

impl StreamView {
    /// Whether the connection takes this write; a read-only one shows no control for it.
    pub(super) fn can(&self, capability: &str, cx: &mut App) -> bool {
        self.caps[capability] == true && !self.read_only(cx)
    }

    pub(super) fn toggle_compose(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.compose.take().is_some() {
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
            at: window.mouse_position(),
            key,
            body,
            headers,
            error: None,
            _subscriptions: subscriptions,
        });
        cx.notify();
    }

    fn close_compose(&mut self, cx: &mut Context<Self>) {
        self.compose = None;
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
        // The form may be closed and opened again before the answer.
        let form = compose.body.entity_id();
        self.commit(
            op,
            |view| &mut view.writing,
            cx,
            move |view, sent, _| {
                let same = view
                    .compose
                    .as_ref()
                    .is_some_and(|c| c.body.entity_id() == form);
                match (sent, &mut view.compose) {
                    (Ok(()), _) if same => view.compose = None,
                    (Err(error), Some(compose)) if same => compose.error = Some(error.message),
                    (Ok(()), _) => {}
                    (Err(error), _) => view.action_error = Some(error.message),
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
        let irreversible = say(common::CONFIRM_IRREVERSIBLE_BODY, cx);
        let question = Question::delete(
            say(studio::STREAM_DELETE_CONFIRM_TITLE, cx).to_string(),
            join_sentences(&[&body, &irreversible]),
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
        let buttons = div()
            .flex()
            .justify_end()
            .gap_by(Space::S2)
            .child(
                action_button("stream-add-message-cancel")
                    .label(say(common::ACTION_CANCEL_LABEL, cx))
                    .variant(ButtonVariant::Dialog)
                    .size(ButtonSize::KiraLg)
                    .on_press(move |_, cx| cancel.update(cx, Self::close_compose)),
            )
            .child(
                primary_button("stream-add-message-submit", say(action, cx), Tone::Primary)
                    .disabled(!self.can_send(cx))
                    .on_press(move |_, cx| view.update(cx, Self::send)),
            );
        Some(popover.child(buttons).into_any_element())
    }
}
