//! The ADE's confirm questions. The shared confirm has fixed test ids and a Cancel the web dialogs
//! do not have.

use std::rc::Rc;

use gpui::{AnyElement, App, Context, IntoElement, ParentElement as _, Styled as _, div};
use kira_core::behaviour::action::AsyncAction;
use kira_core::text::t;
use kira_i18n::messages::catalog::common;
use kira_ui::controls::{ButtonVariant, action_button};
use kira_ui::overlay::{DialogSize, dialog};
use kira_ui::tokens::colours;
use kira_ui::{mark, text};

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
        let yes = action_button("ade-confirm-yes")
            .label(question.yes.clone())
            .variant(if question.danger {
                ButtonVariant::DialogDanger
            } else {
                ButtonVariant::DialogPrimary
            })
            .pending(self.confirm.write.pending())
            .focus_key("ade-confirm-yes")
            .on_press(move |_, cx| view.update(cx, |this, cx| this.answer_yes(cx)));
        let close = cx.entity();
        let mut shell = dialog(
            "ade-confirm-dialog",
            question.title.clone(),
            close_label(cx),
        )
        .size(DialogSize::Sm)
        .destructive(question.danger)
        .close_testid("ade-confirm-close")
        .instance(self.confirm.asked)
        .on_close(move |_, cx| close.update(cx, |this, cx| this.close_question(cx)))
        .body(div().child(text(question.body.clone())));
        if let Some(error) = self.confirm.write.error() {
            let line = div()
                .text_color(colours::ERROR.hsla())
                .child(text(error.to_string()));
            shell = shell.body(mark("ade-confirm-error", line));
        }
        Some(shell.footer(yes).into_any_element())
    }
}

fn close_label(cx: &App) -> String {
    t(cx, common::ACTION_CLOSE_LABEL, &[])
}
