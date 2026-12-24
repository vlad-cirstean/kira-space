//! The password and URI of a connection file: typed values are written only, a saved value shows
//! only through the gated reveal.

use std::time::Duration;

use gpui::{AppContext as _, AsyncWindowContext, Context, Entity, Task, WeakEntity, Window};
use gpui_component::input::InputState;
use kira_core::dialogs::confirm::{Choice, Question, Tone};
use kira_core::text::t;
use kira_i18n::messages::catalog::{common, studio};
use kira_query::client;
use kira_query::error::error_text;
use kira_wire::bridge::{CONNECTIONS_SERVICE_REVEAL, ConnectionsRevealArgs};

use crate::file_dialog::FileDialog;

/// A revealed value hides itself again.
const REVEAL_GRACE: Duration = Duration::from_secs(5 * 60);

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum SecretKind {
    Password,
    Uri,
}

impl SecretKind {
    pub(crate) const ALL: [Self; 2] = [Self::Password, Self::Uri];

    /// The file key, the secret's kind and the suffix of a new secret's name.
    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Password => "password",
            Self::Uri => "uri",
        }
    }
}

/// The name inside a whole-value `${secret:name}` reference.
pub(crate) fn secret_name(reference: &str) -> Option<&str> {
    reference
        .strip_prefix("${secret:")?
        .strip_suffix('}')
        .filter(|name| !name.is_empty() && !name.contains('}'))
}

pub(crate) struct SecretField {
    pub(crate) input: Entity<InputState>,
    /// The saved value while shown. The input then holds it read-only, and it is not typed text.
    pub(crate) revealed: bool,
    pub(crate) visible: bool,
    /// The store took the typed value: the input empties at the next render.
    pub(crate) written: bool,
    pub(crate) error: Option<String>,
    /// Drops the answer of a reveal that was asked before the last change.
    asked: u64,
    grace: Option<Task<()>>,
}

impl SecretField {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<FileDialog>) -> Self {
        Self {
            input: cx.new(|cx| InputState::new(window, cx)),
            revealed: false,
            visible: false,
            written: false,
            error: None,
            asked: 0,
            grace: None,
        }
    }

    /// The text the user typed, not a revealed one.
    pub(crate) fn typed(&self, cx: &gpui::App) -> Option<String> {
        let value = self.input.read(cx).value();
        (!self.revealed && !value.is_empty()).then(|| value.to_string())
    }

    pub(crate) fn clear(&mut self, window: &mut Window, cx: &mut Context<FileDialog>) {
        self.asked += 1;
        self.grace = None;
        self.visible = false;
        let had = std::mem::replace(&mut self.revealed, false);
        if had || !self.input.read(cx).value().is_empty() {
            self.input
                .update(cx, |input, cx| input.set_value("", window, cx));
        }
        cx.notify();
    }
}

impl FileDialog {
    /// The eye: hides a shown value, toggles a typed one, else fetches the saved one.
    pub(crate) fn toggle_secret(
        &mut self,
        kind: SecretKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let saved = self.saved_secret(kind);
        let field = self.secret(kind);
        if field.revealed {
            field.clear(window, cx);
        } else if field.typed(cx).is_some() || !saved {
            field.visible = !field.visible;
            cx.notify();
        } else {
            self.reveal(kind, false, window, cx);
        }
    }

    fn reveal(
        &mut self,
        kind: SecretKind,
        confirmed: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(id) = self.connection_id(cx) else {
            return;
        };
        let field = self.secret(kind);
        field.asked += 1;
        field.error = None;
        let asked = field.asked;
        let call = client::call(
            CONNECTIONS_SERVICE_REVEAL,
            (ConnectionsRevealArgs { id, confirmed },),
            cx,
        );
        cx.spawn_in(window, async move |this, cx| {
            let result = call.wait().await;
            this.update_in(cx, |this, window, cx| {
                if this.secret(kind).asked != asked {
                    return;
                }
                let answer = match result {
                    Ok(answer) => answer,
                    Err(error) => {
                        this.reveal_failed(kind, error_text(&error), cx);
                        return;
                    }
                };
                match answer.outcome.as_str() {
                    // Typed since the eye was pressed: the typed text stays.
                    "revealed" if this.secret(kind).typed(cx).is_some() => {}
                    "revealed" => {
                        let value = match kind {
                            SecretKind::Password => answer.password,
                            SecretKind::Uri => answer.uri,
                        };
                        this.show_secret(kind, value.unwrap_or_default(), window, cx);
                    }
                    "cancelled" => {}
                    "confirmation-required" if !confirmed => {
                        this.confirm_reveal(kind, window, cx);
                    }
                    _ => {
                        let message = answer.error.unwrap_or_else(|| {
                            t(
                                cx,
                                match kind {
                                    SecretKind::Password => {
                                        studio::PROJECT_PASSWORD_REVEAL_FAILED_ERROR
                                    }
                                    SecretKind::Uri => studio::PROJECT_URI_REVEAL_FAILED_ERROR,
                                },
                                &[],
                            )
                        });
                        this.reveal_failed(kind, message, cx);
                    }
                }
            })
            .ok();
        })
        .detach();
    }

    fn reveal_failed(&mut self, kind: SecretKind, message: String, cx: &mut Context<Self>) {
        self.secret(kind).error = Some(message);
        cx.notify();
    }

    fn show_secret(
        &mut self,
        kind: SecretKind,
        value: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let task = cx.spawn_in(
            window,
            async move |this: WeakEntity<Self>, cx: &mut AsyncWindowContext| {
                cx.background_executor().timer(REVEAL_GRACE).await;
                this.update_in(cx, |this, window, cx| this.secret(kind).clear(window, cx))
                    .ok();
            },
        );
        let field = self.secret(kind);
        field.revealed = true;
        field.visible = true;
        field.grace = Some(task);
        field
            .input
            .update(cx, |input, cx| input.set_value(value, window, cx));
        cx.notify();
    }

    fn confirm_reveal(&mut self, kind: SecretKind, window: &mut Window, cx: &mut Context<Self>) {
        let Some(dialog) = self.confirm.clone() else {
            return;
        };
        let name = self.name(cx);
        let (title, message) = match kind {
            SecretKind::Password => (
                studio::PROJECT_PASSWORD_REVEAL_CONFIRM_TITLE,
                studio::PROJECT_PASSWORD_REVEAL_CONFIRM_BODY,
            ),
            SecretKind::Uri => (
                studio::PROJECT_URI_REVEAL_CONFIRM_TITLE,
                studio::PROJECT_URI_REVEAL_CONFIRM_BODY,
            ),
        };
        let question = Question {
            title: t(cx, title, &[]),
            message: t(cx, message, &[("name", name.into())]),
            confirm_label: t(cx, common::ACTION_REVEAL_LABEL, &[]),
            tone: Tone::Primary,
            secondary_label: String::new(),
            run: None,
        };
        let this = cx.entity().downgrade();
        let handle = window.window_handle();
        let answer = move |choice: Choice, cx: &mut gpui::App| {
            if choice != Choice::Confirm {
                return;
            }
            // The confirm dialog is mid-update here.
            cx.defer(move |cx| {
                handle
                    .update(cx, |_, window, cx| {
                        this.update(cx, |this, cx| this.reveal(kind, true, window, cx))
                            .ok();
                    })
                    .ok();
            });
        };
        dialog.update(cx, |d, cx| d.ask(question, answer, cx));
    }
}
