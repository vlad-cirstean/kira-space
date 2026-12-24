//! The ADE's confirm questions, drawn by the shared confirm under the web dialogs' ids.

use std::rc::Rc;

use gpui::{AnyElement, App, Context, IntoElement as _, WindowId};
use kira_core::behaviour::action::AsyncAction;
use kira_core::dialogs::confirm::{self as dialogs, Choice, ConfirmDialog};
use kira_core::text::t;
use kira_core::view::overlays::OverlayRegistry;
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::{common, space};
use kira_ui::overlay::{ConfirmIds, Tone, confirm};

use crate::plan::PlanView;

type Run = Rc<dyn Fn(&mut PlanView, &mut Context<PlanView>)>;

/// What yes does.
pub(crate) enum Yes {
    /// Runs a write on [`Confirm::write`] that the dialog waits for, then closes it.
    Write(Run),
    /// Starts something of its own; the dialog closes at once.
    Start(Run),
}

pub(crate) struct Question {
    pub(crate) title: String,
    pub(crate) body: String,
    pub(crate) yes: String,
    pub(crate) danger: bool,
    pub(crate) run: Yes,
}

#[derive(Default)]
pub(crate) struct Confirm {
    question: Option<Question>,
    pub(crate) write: AsyncAction,
    asked: u64,
}

impl Confirm {
    pub(crate) fn open(&self) -> bool {
        self.question.is_some()
    }
}

/// Asks before unsaved text is dropped; `yes` runs when the user drops it.
pub(crate) fn ask_discard(
    window: WindowId,
    body: Message,
    cx: &mut App,
    yes: impl FnOnce(&mut App) + 'static,
) {
    let Some(overlays) = OverlayRegistry::of(window, cx) else {
        return;
    };
    let question = dialogs::Question::discard(
        t(cx, space::ADE_WORKFLOW_DISCARD_CONFIRM_TITLE, &[]),
        t(cx, body, &[]),
        cx,
    );
    overlays
        .confirm
        .update(cx, |dialog: &mut ConfirmDialog, cx| {
            dialog.ask(
                question,
                move |choice, cx| {
                    if choice == Choice::Confirm {
                        yes(cx);
                    }
                },
                cx,
            );
        });
}

impl PlanView {
    pub(crate) fn ask(&mut self, question: Question, cx: &mut Context<Self>) {
        self.confirm.write.reset();
        self.confirm.asked += 1;
        self.confirm.question = Some(question);
        cx.notify();
    }

    pub(crate) fn close_question(&mut self, cx: &mut Context<Self>) {
        self.confirm.question = None;
        cx.notify();
    }

    fn answer_yes(&mut self, cx: &mut Context<Self>) {
        match self.confirm.question.as_ref().map(|q| &q.run) {
            Some(Yes::Write(write)) => {
                let write = write.clone();
                write(self, cx);
            }
            Some(Yes::Start(start)) => {
                let start = start.clone();
                self.close_question(cx);
                start(self, cx);
            }
            None => {}
        }
    }

    pub(crate) fn confirm_dialog(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let question = self.confirm.question.as_ref()?;
        let view = cx.entity();
        let close = cx.entity();
        let error = self.confirm.write.error().map(ToString::to_string);
        let element = confirm(
            question.title.clone(),
            question.body.clone(),
            question.yes.clone(),
            "",
            t(cx, common::ACTION_CLOSE_LABEL, &[]),
        )
        .ids(ConfirmIds {
            dialog: "ade-confirm-dialog".into(),
            confirm: "ade-confirm-yes".into(),
            close: "ade-confirm-close".into(),
            error: "ade-confirm-error".into(),
        })
        .tone(if question.danger {
            Tone::Danger
        } else {
            Tone::Primary
        })
        .pending(self.confirm.write.pending())
        .error(error.unwrap_or_default())
        .top(self.is_top(&self.confirm_layer, cx))
        .question(self.confirm.asked)
        .on_confirm(move |_, cx| view.update(cx, |this, cx| this.answer_yes(cx)))
        .on_cancel(move |_, cx| close.update(cx, |this, cx| this.close_question(cx)));
        Some(element.into_any_element())
    }
}
