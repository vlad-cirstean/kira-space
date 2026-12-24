//! A file edited as a form and as its text over one draft. Form edits become node edits the server
//! applies to the text, one call at a time, and the model follows what the server answers.

use std::future::Future;

use gpui::Context;
use kira_ui::timer::Debounce;
use kira_wire::configfs::{Edit, FormResult, Problem};
use serde_json::Value;

use super::draft::{ApplyQueue, GuardedDraft};

/// The owner's state the flow moves.
pub struct FormParts<'a, V: 'static> {
    pub draft: &'a mut GuardedDraft<String>,
    pub queue: &'a mut ApplyQueue,
    pub apply: &'a mut Debounce<V>,
    /// The form's model and the one the draft text decodes to; edits are their difference.
    pub model: &'a mut Value,
    pub baseline: &'a mut Value,
    pub problem: &'a mut Option<Problem>,
    /// The text the model was last read from.
    pub decoded: &'a mut Option<String>,
}

pub trait FormFlow: Sized + 'static {
    fn parts(&mut self) -> FormParts<'_, Self>;

    /// What turns the baseline into the model.
    fn edits(&mut self) -> Vec<Edit>;

    fn call_form(
        &self,
        text: String,
        edits: Vec<Edit>,
        cx: &mut Context<Self>,
    ) -> impl Future<Output = Result<FormResult, String>> + 'static;

    /// Writes the draft once the form's last edit is in it.
    fn commit(&mut self, cx: &mut Context<Self>);

    /// Told whether the last read of the draft gave no model.
    fn read_failed(&mut self, _failed: bool) {}

    fn ask_form(
        &self,
        text: String,
        edits: Vec<Edit>,
        cx: &mut Context<Self>,
        done: impl FnOnce(&mut Self, Result<FormResult, String>, &mut Context<Self>) + 'static,
    ) {
        let call = self.call_form(text, edits, cx);
        cx.spawn(async move |this, cx| {
            let result = call.await;
            this.update(cx, |this, cx| done(this, result, cx)).ok();
        })
        .detach();
    }

    /// Re-reads the model from the draft text.
    fn read_form(&mut self, cx: &mut Context<Self>) {
        let parts = self.parts();
        let text = parts.draft.draft().clone();
        *parts.decoded = Some(text.clone());
        self.ask_form(text.clone(), Vec::new(), cx, move |this, result, cx| {
            if *this.parts().draft.draft() != text {
                return;
            }
            let failed = match result {
                Ok(result) => {
                    let failed = result.problem.is_some();
                    let parts = this.parts();
                    *parts.problem = result.problem;
                    if !result.value.is_null() {
                        parts.baseline.clone_from(&result.value);
                        *parts.model = result.value;
                    }
                    failed
                }
                Err(message) => {
                    *this.parts().problem = Some(problem_of(message));
                    true
                }
            };
            this.read_failed(failed);
            cx.notify();
        });
    }

    /// Sends the model's edits to the draft text.
    fn apply_form(&mut self, cx: &mut Context<Self>) {
        cx.notify();
        if self.parts().queue.queue() {
            return;
        }
        let edits = self.edits();
        if edits.is_empty() {
            self.finish_apply(cx);
            return;
        }
        let parts = self.parts();
        parts.queue.sent();
        let sent = parts.model.clone();
        let text = parts.draft.draft().clone();
        self.ask_form(text.clone(), edits, cx, move |this, result, cx| {
            let parts = this.parts();
            parts.queue.answered();
            // Discarded or typed over meanwhile: the answer belongs to a text that is gone.
            if *parts.draft.draft() != text {
                parts.queue.take_again();
                parts.queue.drop_save();
                cx.notify();
                return;
            }
            match result {
                Ok(result) => {
                    *parts.decoded = Some(result.text.clone());
                    parts.draft.edit(result.text);
                    *parts.problem = result.problem;
                    *parts.baseline = if result.value.is_null() {
                        sent
                    } else {
                        result.value
                    };
                }
                Err(message) => {
                    *parts.problem = Some(problem_of(message));
                    // Text typed during the failed call still has to be sent.
                    if parts.queue.take_again() {
                        this.apply_form(cx);
                    } else {
                        parts.queue.drop_save();
                    }
                    cx.notify();
                    return;
                }
            }
            if this.parts().queue.take_again() {
                this.apply_form(cx);
            } else {
                this.finish_apply(cx);
            }
            cx.notify();
        });
    }

    fn finish_apply(&mut self, cx: &mut Context<Self>) {
        let parts = self.parts();
        if parts.queue.take_save() && parts.problem.is_none() {
            self.commit(cx);
        }
    }

    /// Saves what the form shows: its last edit lands first.
    fn save_form(&mut self, cx: &mut Context<Self>) {
        let parts = self.parts();
        parts.apply.cancel();
        parts.queue.save_after();
        self.apply_form(cx);
    }
}

fn problem_of(message: String) -> Problem {
    Problem {
        message,
        ..Problem::default()
    }
}
