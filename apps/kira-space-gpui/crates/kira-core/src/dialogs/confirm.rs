//! The confirm dialog: one question at a time. A second question settles the first as a decline.
//! An answer runs once the dialog's update ended, so it may ask the next question.

use gpui::{App, Context, Task};
use kira_i18n::format::join_sentences;
use kira_i18n::messages::catalog::common;
use kira_ui::overlay::ConfirmIds;

use crate::text::t;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tone {
    /// Discards or deletes: the confirm button is red and focus starts on the cancel side.
    #[default]
    Danger,
    Primary,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Confirm,
    Secondary,
    Cancel,
}

/// Work to do on confirm. The dialog stays open with a busy button, shows a failure inline and
/// closes when the work succeeds.
pub type Run = Box<dyn FnOnce(&mut App) -> Task<Result<(), String>>>;

pub struct Question {
    pub title: String,
    pub message: String,
    pub confirm_label: String,
    pub tone: Tone,
    /// A second button beside confirm (Discard beside Save). Empty: none.
    pub secondary_label: String,
    pub run: Option<Run>,
}

impl Question {
    /// A red confirm button reading `confirm_label`, with nothing beside it.
    pub fn danger(title: String, message: String, confirm_label: String) -> Self {
        Self {
            title,
            message,
            confirm_label,
            tone: Tone::Danger,
            secondary_label: String::new(),
            run: None,
        }
    }

    /// A primary confirm button, for a step that destroys nothing.
    pub fn plain(title: String, message: String, confirm_label: String) -> Self {
        Self {
            tone: Tone::Primary,
            ..Self::danger(title, message, confirm_label)
        }
    }

    /// Adds the second button. Only [`ConfirmDialog::ask`] reports its press.
    pub fn secondary(mut self, label: String) -> Self {
        self.secondary_label = label;
        self
    }

    /// Draws the dialog under these test ids.
    pub fn ids(self, ids: ConfirmIds) -> Asked {
        Asked {
            question: self,
            ids: Some(ids),
        }
    }

    /// Asks before deleting: the button reads Delete.
    pub fn delete(title: String, message: String, cx: &App) -> Self {
        Self::danger(title, message, t(cx, common::ACTION_DELETE_LABEL, &[]))
    }

    /// Asks before unsaved edits are dropped: the button reads Discard.
    pub fn discard(title: String, message: String, cx: &App) -> Self {
        Self::danger(title, message, t(cx, common::ACTION_DISCARD_LABEL, &[]))
    }
}

/// A [`Question`] with the test ids its dialog is drawn under, where they are not the shared ones.
pub struct Asked {
    question: Question,
    ids: Option<ConfirmIds>,
}

impl From<Question> for Asked {
    fn from(question: Question) -> Self {
        Self {
            question,
            ids: None,
        }
    }
}

/// `body`, then the sentence saying the step cannot be undone.
pub fn irreversible(body: &str, cx: &App) -> String {
    join_sentences(&[body, &t(cx, common::CONFIRM_IRREVERSIBLE_BODY, &[])])
}

type Answer = Box<dyn FnOnce(Choice, &mut App)>;

#[derive(Default)]
pub struct ConfirmDialog {
    open: bool,
    question: u64,
    title: String,
    message: String,
    tone: Tone,
    confirm_label: String,
    secondary_label: String,
    ids: Option<ConfirmIds>,
    run: Option<Run>,
    answer: Option<Answer>,
    busy: bool,
    error: Option<String>,
    task: Option<Task<()>>,
}

impl ConfirmDialog {
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// The number of the question shown, so a view tells a new one from a redraw.
    pub fn question(&self) -> u64 {
        self.question
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    pub fn message(&self) -> &str {
        &self.message
    }

    pub fn tone(&self) -> Tone {
        self.tone
    }

    pub fn confirm_label(&self) -> &str {
        &self.confirm_label
    }

    pub fn secondary_label(&self) -> &str {
        &self.secondary_label
    }

    pub fn ids(&self) -> Option<&ConfirmIds> {
        self.ids.as_ref()
    }

    pub fn busy(&self) -> bool {
        self.busy
    }

    pub fn error(&self) -> &str {
        self.error.as_deref().unwrap_or_default()
    }

    /// Shows `question`; `answer` gets the choice. A question still open is declined first.
    pub fn ask(
        &mut self,
        question: impl Into<Asked>,
        answer: impl FnOnce(Choice, &mut App) + 'static,
        cx: &mut Context<Self>,
    ) {
        let Asked { question, ids } = question.into();
        let previous = self.answer.take();
        self.question += 1;
        self.title = question.title;
        self.message = question.message;
        self.tone = question.tone;
        self.confirm_label = question.confirm_label;
        self.secondary_label = question.secondary_label;
        self.ids = ids;
        self.run = question.run;
        self.error = None;
        self.busy = false;
        self.task = None;
        self.answer = Some(Box::new(answer));
        self.open = true;
        cx.notify();
        if let Some(previous) = previous {
            cx.defer(move |cx| previous(Choice::Cancel, cx));
        }
    }

    fn finish(&mut self, choice: Choice, cx: &mut Context<Self>) {
        let answer = self.answer.take();
        self.open = false;
        self.run = None;
        self.task = None;
        cx.notify();
        if let Some(answer) = answer {
            cx.defer(move |cx| answer(choice, cx));
        }
    }

    pub fn accept(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let Some(run) = self.run.take() else {
            self.finish(Choice::Confirm, cx);
            return;
        };
        self.busy = true;
        self.error = None;
        self.task = Some(cx.spawn(async move |this, cx| {
            // Outside the dialog's update: the work may ask a question itself.
            let work = cx.update(run);
            let result = work.await;
            this.update(cx, |dialog, cx| {
                dialog.busy = false;
                match result {
                    Ok(()) => dialog.finish(Choice::Confirm, cx),
                    Err(message) => {
                        dialog.error = Some(message);
                        cx.notify();
                    }
                }
            })
            .ok();
        }));
        cx.notify();
    }

    pub fn accept_secondary(&mut self, cx: &mut Context<Self>) {
        if !self.busy {
            self.finish(Choice::Secondary, cx);
        }
    }

    pub fn cancel(&mut self, cx: &mut Context<Self>) {
        if !self.busy {
            self.finish(Choice::Cancel, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use gpui::{AppContext as _, TestAppContext};

    use super::*;

    fn question(run: Option<Run>) -> Question {
        Question {
            title: "t".into(),
            message: "m".into(),
            confirm_label: "ok".into(),
            tone: Tone::Primary,
            secondary_label: String::new(),
            run,
        }
    }

    #[gpui::test]
    fn a_second_question_declines_the_first(cx: &mut TestAppContext) {
        let dialog = cx.new(|_| ConfirmDialog::default());
        let seen = Rc::new(RefCell::new(Vec::new()));
        for name in ["first", "second"] {
            let seen = seen.clone();
            dialog.update(cx, |d, cx| {
                d.ask(
                    question(None),
                    move |choice, _| seen.borrow_mut().push((name, choice)),
                    cx,
                );
            });
        }
        dialog.update(cx, |d, cx| d.accept(cx));
        assert_eq!(
            *seen.borrow(),
            [("first", Choice::Cancel), ("second", Choice::Confirm)]
        );
        assert!(!dialog.read_with(cx, |d, _| d.is_open()));
    }

    #[gpui::test]
    fn an_answer_may_ask_the_next_question(cx: &mut TestAppContext) {
        let dialog = cx.new(|_| ConfirmDialog::default());
        let again = dialog.clone();
        dialog.update(cx, |d, cx| {
            d.ask(
                question(None),
                move |_, cx| {
                    again.update(cx, |d, cx| d.ask(question(None), |_, _| {}, cx));
                },
                cx,
            );
        });
        dialog.update(cx, |d, cx| d.accept(cx));
        assert!(
            dialog.read_with(cx, |d, _| d.is_open()),
            "the second question stays"
        );
    }

    #[gpui::test]
    fn a_failed_run_keeps_the_dialog_open_with_the_error(cx: &mut TestAppContext) {
        let dialog = cx.new(|_| ConfirmDialog::default());
        let run: Run = Box::new(|cx| cx.spawn(async move |_| Err("denied".to_owned())));
        dialog.update(cx, |d, cx| d.ask(question(Some(run)), |_, _| {}, cx));
        dialog.update(cx, |d, cx| d.accept(cx));
        assert!(dialog.read_with(cx, |d, _| d.busy()));
        cx.run_until_parked();
        dialog.read_with(cx, |d, _| {
            assert!(d.is_open() && !d.busy());
            assert_eq!(d.error(), "denied");
        });
    }
}
