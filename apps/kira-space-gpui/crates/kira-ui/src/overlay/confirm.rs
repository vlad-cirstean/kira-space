//! The confirm dialog: title, message, optional inline error, Cancel, an optional second button and
//! the confirm button. A danger confirm opens focused on the X, so Enter closes it; a primary one
//! opens on the confirm button. While `pending` every button is inert and the dialog cannot close.

use std::rc::Rc;

use gpui::{
    AnyElement, App, IntoElement, ParentElement as _, RenderOnce, SharedString, Styled as _,
    Window, div, px,
};

use crate::mark::{mark, text};
use crate::overlay::Callback;
use crate::overlay::dialog::{DialogSize, dialog};
use crate::overlay::parts::{Action, Look, action_button, focus_handle};
use crate::style::{KiraStyle as _, TextSize};
use crate::tokens::{colours, lengths};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Tone {
    Danger,
    Primary,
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
    error: SharedString,
    top: bool,
    inline: bool,
    extra: Vec<AnyElement>,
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
        error: SharedString::default(),
        top: true,
        inline: false,
        extra: Vec::new(),
        on_confirm: None,
        on_secondary: None,
        on_cancel: None,
    }
}

impl Confirm {
    #[must_use]
    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }

    /// A second button beside confirm (Discard beside Save).
    #[must_use]
    pub fn secondary(mut self, label: impl Into<SharedString>) -> Self {
        self.secondary_label = label.into();
        self
    }

    #[must_use]
    pub fn pending(mut self, on: bool) -> Self {
        self.pending = on;
        self
    }

    /// A failure of the confirmed work, shown inline.
    #[must_use]
    pub fn error(mut self, error: impl Into<SharedString>) -> Self {
        self.error = error.into();
        self
    }

    #[must_use]
    pub fn top(mut self, on: bool) -> Self {
        self.top = on;
        self
    }

    #[must_use]
    pub fn inline(mut self, on: bool) -> Self {
        self.inline = on;
        self
    }

    #[must_use]
    pub fn child(mut self, child: impl IntoElement) -> Self {
        self.extra.push(child.into_any_element());
        self
    }

    #[must_use]
    pub fn on_confirm(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_confirm = Some(Rc::new(f));
        self
    }

    #[must_use]
    pub fn on_secondary(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_secondary = Some(Rc::new(f));
        self
    }

    /// Cancel, the X and Escape.
    #[must_use]
    pub fn on_cancel(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_cancel = Some(Rc::new(f));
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
        let confirm_focus = focus_handle(window, cx, format!("{ID}:confirm"));
        let cancel_focus = focus_handle(window, cx, format!("{ID}:cancel"));
        let secondary_focus = focus_handle(window, cx, format!("{ID}:secondary"));
        let cancel = unless(self.pending, self.on_cancel);

        let mut dialog = dialog(ID, self.title, self.close_label)
            .size(DialogSize::Sm)
            .destructive(danger)
            .top(self.top)
            .inline(self.inline)
            .initial_focus(&confirm_focus);
        if let Some(cancel) = &cancel {
            let cancel = cancel.clone();
            dialog = dialog.on_close(move |window, cx| cancel(window, cx));
        }

        if !self.message.is_empty() {
            dialog = dialog.body(mark(
                format!("{ID}-message"),
                div().child(text(self.message)),
            ));
        }
        for child in self.extra {
            dialog = dialog.body(child);
        }
        if !self.error.is_empty() {
            dialog = dialog.body(
                mark(
                    format!("{ID}-error"),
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

        dialog = dialog.footer(action_button(Action {
            testid: format!("{ID}-cancel").into(),
            label: self.cancel_label,
            look: Look::Plain,
            pending: false,
            disabled: self.pending,
            focus: cancel_focus,
            on_click: cancel,
        }));
        if !self.secondary_label.is_empty() {
            dialog = dialog.footer(action_button(Action {
                testid: format!("{ID}-secondary").into(),
                label: self.secondary_label,
                look: Look::Plain,
                pending: false,
                disabled: self.pending,
                focus: secondary_focus,
                on_click: unless(self.pending, self.on_secondary),
            }));
        }
        dialog.footer(action_button(Action {
            testid: format!("{ID}-confirm").into(),
            label: self.confirm_label,
            look: if danger { Look::Danger } else { Look::Primary },
            pending: self.pending,
            disabled: false,
            focus: confirm_focus,
            on_click: unless(self.pending, self.on_confirm),
        }))
    }
}
