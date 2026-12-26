//! The password and URI of a connection file: typed values are written only, a saved value shows
//! only through the gated reveal.

use gpui::{App, AppContext as _, Context, Entity, Window};
use gpui_component::input::InputState;
use kira_core::dialogs::confirm::Question;
use kira_core::text::t;
use kira_core::view::reveal::{Answer, Ask, Revealed, Reveals, reveal};
use kira_core::work::git_credential::Secret;
use kira_i18n::messages::catalog::{common, studio};
use kira_query::client;
use kira_wire::bridge::{CONNECTIONS_SERVICE_REVEAL, ConnectionsRevealArgs};

use crate::file_dialog::{FileDialog, Section};

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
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

/// The reveal of one stored secret of a connection; `absent` stands for an answer without it.
pub(crate) fn stored_secret_ask(
    kind: SecretKind,
    id: String,
    name: String,
    absent: Option<String>,
    cx: &App,
) -> Ask {
    let (title, message, failed) = match kind {
        SecretKind::Password => (
            studio::PROJECT_PASSWORD_REVEAL_CONFIRM_TITLE,
            studio::PROJECT_PASSWORD_REVEAL_CONFIRM_BODY,
            studio::PROJECT_PASSWORD_REVEAL_FAILED_ERROR,
        ),
        SecretKind::Uri => (
            studio::PROJECT_URI_REVEAL_CONFIRM_TITLE,
            studio::PROJECT_URI_REVEAL_CONFIRM_BODY,
            studio::PROJECT_URI_REVEAL_FAILED_ERROR,
        ),
    };
    let question = Question::plain(
        t(cx, title, &[]),
        t(cx, message, &[("name", name.into())]),
        t(cx, common::ACTION_REVEAL_LABEL, &[]),
    );
    Ask::new(question, t(cx, failed, &[]), move |confirmed, cx| {
        let call = client::call(
            CONNECTIONS_SERVICE_REVEAL,
            (ConnectionsRevealArgs {
                id: id.clone(),
                confirmed,
            },),
            cx,
        );
        let absent = absent.clone();
        cx.spawn(async move |_| {
            call.wait().await.map(|r| {
                let value = match kind {
                    SecretKind::Password => r.password,
                    SecretKind::Uri => r.uri,
                };
                Answer::new(r.outcome, value.or(absent), r.error)
            })
        })
    })
}

pub(crate) struct SecretField {
    pub(crate) input: Entity<InputState>,
    pub(crate) visible: bool,
    /// The store took the typed value: the input empties at the next render.
    pub(crate) written: bool,
    pub(crate) error: Option<String>,
    /// Whether a value was saved and could be fetched, at the last render.
    flags: (bool, bool),
}

impl SecretField {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<FileDialog>) -> Self {
        Self {
            input: cx.new(|cx| InputState::new(window, cx)),
            visible: false,
            written: false,
            error: None,
            flags: (false, false),
        }
    }

    fn empty(&self, window: &mut Window, cx: &mut Context<FileDialog>) {
        if !self.input.read(cx).value().is_empty() {
            self.input
                .update(cx, |input, cx| input.set_value("", window, cx));
        }
    }
}

impl Reveals for FileDialog {
    type Key = SecretKind;

    fn revealed(&mut self) -> &mut Revealed<Self> {
        &mut self.revealed
    }

    fn ask(&self, key: &SecretKind, cx: &App) -> Ask {
        let id = self.connection_id(cx).unwrap_or_default();
        // A stored secret can be empty: that shows as such.
        stored_secret_ask(*key, id, self.name(cx), Some(String::new()), cx)
    }

    fn failed(&mut self, key: &SecretKind, message: String) {
        self.secret(*key).error = Some(message);
    }

    fn shown(&mut self, key: &SecretKind, window: &mut Window, cx: &mut Context<Self>) {
        // Typed since the eye was pressed: the typed text stays.
        if !self.secret_ref(*key).input.read(cx).value().is_empty() {
            self.revealed.forget(key);
            return;
        }
        let Some(mut value) = self.revealed.take(key) else {
            return;
        };
        let field = self.secret(*key);
        field.visible = true;
        field
            .input
            .update(cx, |input, cx| input.set_value(value.take(), window, cx));
    }

    fn expired(&mut self, key: &SecretKind, window: &mut Window, cx: &mut Context<Self>) {
        self.clear_secret(*key, window, cx);
    }
}

impl FileDialog {
    /// Whether the field holds typed text, not a revealed value.
    pub(crate) fn has_typed(&self, kind: SecretKind, cx: &App) -> bool {
        self.revealed.get(&kind).is_none()
            && !self.secret_ref(kind).input.read(cx).value().is_empty()
    }

    /// The text the user typed.
    pub(crate) fn typed(&self, kind: SecretKind, cx: &App) -> Option<Secret> {
        self.has_typed(kind, cx)
            .then(|| Secret::from(self.secret_ref(kind).input.read(cx).value().to_string()))
    }

    /// Empties the field, shown or typed, and drops any reveal of it.
    pub(crate) fn clear_secret(
        &mut self,
        kind: SecretKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.revealed.forget(&kind);
        let field = self.secret(kind);
        field.visible = false;
        field.empty(window, cx);
        cx.notify();
    }

    /// A field that is gone, or whose saved value changed, keeps no shown value and waits for no
    /// answer. Typed text stays.
    pub(crate) fn settle_secrets(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let general = self.section == Section::General && !self.picking;
        for kind in SecretKind::ALL {
            let present = general && self.has_secret(kind);
            let flags = (
                self.saved_secret(kind),
                self.connection_id(cx).is_some() && self.storage_available(cx),
            );
            let changed = std::mem::replace(&mut self.secret(kind).flags, flags) != flags;
            if present && !changed {
                continue;
            }
            let shown = self.revealed.get(&kind).is_some();
            self.revealed.forget(&kind);
            let field = self.secret(kind);
            field.visible = false;
            if shown {
                field.empty(window, cx);
            }
        }
    }

    /// The eye: hides a shown value, toggles a typed one, else fetches the saved one.
    pub(crate) fn toggle_secret(
        &mut self,
        kind: SecretKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.revealed.get(&kind).is_some() {
            self.clear_secret(kind, window, cx);
        } else if self.has_typed(kind, cx) || !self.saved_secret(kind) {
            let field = self.secret(kind);
            field.visible = !field.visible;
            cx.notify();
        } else if self.connection_id(cx).is_some() {
            self.secret(kind).error = None;
            reveal(self, kind, window, cx);
        }
    }
}
