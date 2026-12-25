//! The confirm dialog: title, message, optional inline error, Cancel, an optional second button and
//! the confirm button. A danger confirm opens focused on the X, so Enter closes it; a primary one
//! opens on the confirm button. While `pending` every button is inert and the dialog cannot close.
//! A surface with its own web dialog renames the test ids ([`ConfirmIds`]) and may drop Cancel.

use std::rc::Rc;

use gpui::{
    AnyElement, App, IntoElement, ParentElement as _, RenderOnce, SharedString, Styled as _,
    Window, div, px,
};

use crate::controls::{ButtonVariant, focus_for};
use crate::mark::{mark, text};
use crate::overlay::{
    Callback,
    dialog::{DialogSize, dialog},
    parts::{Action, action_button},
};
use crate::{
    setters::setters,
    style::{KiraStyle as _, TextSize},
    tokens::{colours, lengths},
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Tone {
    Danger,
    Primary,
}

/// The test ids of a confirm that is not the app's shared one.
#[derive(Clone)]
pub struct ConfirmIds {
    pub dialog: SharedString,
    pub confirm: SharedString,
    /// The X.
    pub close: SharedString,
    pub error: SharedString,
}

#[derive(IntoElement)]
pub struct Confirm {
    title: SharedString,
    message: SharedString,
    confirm_label: SharedString,
    cancel_label: SharedString,
    secondary_label: SharedString,
    close_label: SharedString,
    tone: Tone,
    pending: bool,
    disabled: bool,
    error: SharedString,
    top: bool,
    inline: bool,
    ring_close: bool,
    question: u64,
    extra: Vec<AnyElement>,
    ids: Option<ConfirmIds>,
    on_confirm: Option<Callback>,
    on_secondary: Option<Callback>,
    on_cancel: Option<Callback>,
}

/// A confirm. The labels are copy the host resolves; `close_label` names the X.
pub fn confirm(
    title: impl Into<SharedString>,
    message: impl Into<SharedString>,
    confirm_label: impl Into<SharedString>,
    cancel_label: impl Into<SharedString>,
    close_label: impl Into<SharedString>,
) -> Confirm {
    Confirm {
        title: title.into(),
        message: message.into(),
        confirm_label: confirm_label.into(),
        cancel_label: cancel_label.into(),
        secondary_label: SharedString::default(),
        close_label: close_label.into(),
        tone: Tone::Danger,
        pending: false,
        disabled: false,
        error: SharedString::default(),
        top: true,
        inline: false,
        ring_close: false,
        question: 0,
        extra: Vec::new(),
        ids: None,
        on_confirm: None,
        on_secondary: None,
        on_cancel: None,
    }
}

setters!(Confirm {
    tone: val(Tone),
    pending: val(bool),
    /// Only the confirm button: there is nothing to confirm yet.
    disabled: val(bool),
    /// A failure of the confirmed work, shown inline.
    error: text,
    top: val(bool),
    inline: val(bool),
    /// See [`Dialog::ring_close`](crate::overlay::Dialog::ring_close).
    ring_close: val(bool),
    /// Numbers the question: a new one takes the first focus again, as a new dialog does.
    question: val(u64),
    on_confirm: cb,
    on_secondary: cb,
    /// Cancel, the X and Escape.
    on_cancel: cb,
});

impl Confirm {
    #[must_use]
    pub fn ids(mut self, ids: ConfirmIds) -> Self {
        self.ids = Some(ids);
        self
    }

    /// A second button beside confirm (Discard beside Save).
    #[must_use]
    pub fn secondary(mut self, label: impl Into<SharedString>) -> Self {
        self.secondary_label = label.into();
        self
    }

    #[must_use]
    pub fn child(mut self, child: impl IntoElement) -> Self {
        self.extra.push(child.into_any_element());
        self
    }
}

const ID: &str = "confirm-dialog";

/// Runs `f` unless the dialog is busy.
fn unless(pending: bool, f: Option<Callback>) -> Option<Callback> {
    f.map(|f| -> Callback {
        Rc::new(move |window, cx| {
            if !pending {
                f(window, cx);
            }
        })
    })
}

impl RenderOnce for Confirm {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let danger = self.tone == Tone::Danger;
        let renamed = self.ids.is_some();
        let ids = self.ids.unwrap_or_else(|| ConfirmIds {
            dialog: ID.into(),
            confirm: format!("{ID}-confirm").into(),
            close: format!("{ID}-close").into(),
            error: format!("{ID}-error").into(),
        });
        let confirm_focus = focus_for(&ids.confirm, window, cx);
        let cancel = unless(self.pending, self.on_cancel);

        let mut dialog = dialog(ids.dialog.clone(), self.title, self.close_label)
            .size(DialogSize::Sm)
            .destructive(danger)
            .raised(true)
            .ring_close(self.ring_close)
            .top(self.top)
            .inline(self.inline)
            .instance(self.question)
            .initial_focus(&confirm_focus);
        if let Some(cancel) = &cancel {
            let cancel = cancel.clone();
            dialog = dialog.on_close(move |window, cx| cancel(window, cx));
        }

        if !self.message.is_empty() {
            dialog = dialog.body(mark(
                format!("{}-message", ids.dialog),
                div().child(text(self.message)),
            ));
        }
        for child in self.extra {
            dialog = dialog.body(child);
        }
        if !self.error.is_empty() {
            dialog = dialog.body(
                mark(
                    ids.error,
                    div()
                        .p(px(lengths::S_2))
                        .radius_sm()
                        .text_scale(TextSize::Md)
                        .text_color(colours::ERROR.hsla())
                        .child(text(self.error)),
                )
                .variant("error"),
            );
        }

        if renamed {
            dialog = dialog.close_testid(ids.close);
        }
        // An empty label drops Cancel: the X and Escape still cancel.
        if !self.cancel_label.is_empty() {
            dialog = dialog.footer(action_button(Action {
                testid: format!("{ID}-cancel").into(),
                label: self.cancel_label,
                variant: ButtonVariant::Dialog,
                pending: false,
                disabled: self.pending,
                focus_key: None,
                focus: None,
                on_click: cancel,
            }));
        }
        if !self.secondary_label.is_empty() {
            dialog = dialog.footer(action_button(Action {
                testid: format!("{ID}-secondary").into(),
                label: self.secondary_label,
                variant: ButtonVariant::Dialog,
                pending: false,
                disabled: self.pending,
                focus_key: None,
                focus: None,
                on_click: unless(self.pending, self.on_secondary),
            }));
        }
        dialog.footer(action_button(Action {
            testid: ids.confirm,
            label: self.confirm_label,
            variant: if danger {
                ButtonVariant::DialogDanger
            } else {
                ButtonVariant::DialogPrimary
            },
            pending: self.pending,
            disabled: self.disabled,
            focus_key: None,
            focus: Some(confirm_focus),
            on_click: unless(self.pending || self.disabled, self.on_confirm),
        }))
    }
}
