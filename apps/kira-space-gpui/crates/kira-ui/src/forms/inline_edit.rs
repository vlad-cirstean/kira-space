//! Inline row-name editing: Enter and blur commit, Escape cancels, as does a blank or unchanged
//! name. A commit the owner refuses keeps the field open with its error.

use gpui::{
    App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, Styled as _, Subscription, Window, div,
};
use gpui_component::input::{InputEvent, InputState};

use super::input::{InputAppearance, InputSize, error_text, form_input};

/// What a key or blur asks the owner to do.
#[derive(Debug, Eq, PartialEq)]
pub enum Step {
    Commit(String),
    Cancel,
    Ignore,
}

/// The decision structure of an inline edit, apart from the input it drives.
#[derive(Debug)]
pub struct EditLogic {
    source: String,
    text: String,
    dirty: bool,
    settled: bool,
    /// The field closes after its first commit or cancel, so the blur after an Enter is ignored.
    once: bool,
    /// A blank commit is valid, as in a settings field; otherwise blank cancels.
    allow_empty: bool,
    trim: bool,
}

impl EditLogic {
    pub fn new(source: impl Into<String>, once: bool, allow_empty: bool, trim: bool) -> Self {
        let source = source.into();
        Self {
            text: source.clone(),
            source,
            dirty: false,
            settled: false,
            once,
            allow_empty,
            trim,
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn input(&mut self, text: impl Into<String>) {
        self.text = text.into();
        self.dirty = true;
    }

    /// The stored value changed: it replaces the text only while no unsaved edit is held.
    pub fn set_source(&mut self, source: impl Into<String>) {
        self.source = source.into();
        if !self.dirty {
            self.text = self.source.clone();
        }
    }

    pub fn cancel(&mut self) -> Step {
        if self.settled {
            return Step::Ignore;
        }
        self.settled = self.once;
        self.text = self.source.clone();
        self.dirty = false;
        Step::Cancel
    }

    pub fn commit(&mut self) -> Step {
        if self.settled {
            return Step::Ignore;
        }
        let next = if self.trim {
            self.text.trim()
        } else {
            &self.text
        };
        if next == self.source || (next.is_empty() && !self.allow_empty) {
            return self.cancel();
        }
        Step::Commit(next.to_owned())
    }

    /// The owner took (`true`) or refused the committed text.
    pub fn committed(&mut self, accepted: bool) {
        if accepted {
            self.settled = self.once;
            self.dirty = false;
        }
    }
}

type Commit = Box<dyn Fn(&str, &mut Window, &mut App) -> Result<(), SharedString>>;
type Cancel = Box<dyn Fn(&mut Window, &mut App)>;

pub struct InlineEdit {
    testid: SharedString,
    label: SharedString,
    state: Entity<InputState>,
    logic: EditLogic,
    error: Option<SharedString>,
    on_commit: Commit,
    on_cancel: Cancel,
    _subscription: Subscription,
}

impl InlineEdit {
    /// A field over `name`; `label` is its accessible name.
    /// `on_commit` returns the refusal, if any.
    pub fn new(
        testid: impl Into<SharedString>,
        label: impl Into<SharedString>,
        name: &str,
        on_commit: impl Fn(&str, &mut Window, &mut App) -> Result<(), SharedString> + 'static,
        on_cancel: impl Fn(&mut Window, &mut App) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let state = cx.new(|cx| InputState::new(window, cx).default_value(name.to_owned()));
        let subscription =
            cx.subscribe_in(
                &state,
                window,
                |this, state, event, window, cx| match event {
                    InputEvent::Change => {
                        let value = state.read(cx).value();
                        this.logic.input(value.to_string());
                    }
                    InputEvent::PressEnter { .. } | InputEvent::Blur => this.commit(window, cx),
                    InputEvent::Focus => {}
                },
            );
        Self {
            testid: testid.into(),
            label: label.into(),
            state,
            logic: EditLogic::new(name, true, false, true),
            error: None,
            on_commit: Box::new(on_commit),
            on_cancel: Box::new(on_cancel),
            _subscription: subscription,
        }
    }

    pub fn commit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.logic.commit() {
            Step::Commit(text) => match (self.on_commit)(&text, window, cx) {
                Ok(()) => {
                    self.logic.committed(true);
                    self.error = None;
                }
                Err(error) => self.error = Some(error),
            },
            Step::Cancel => (self.on_cancel)(window, cx),
            Step::Ignore => {}
        }
        cx.notify();
    }

    pub fn cancel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.logic.cancel() == Step::Cancel {
            self.error = None;
            (self.on_cancel)(window, cx);
        }
        cx.notify();
    }
}

impl Render for InlineEdit {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let input = form_input(self.testid.clone(), &self.state)
            .label(self.label.clone())
            .size(InputSize::Kira)
            .appearance(InputAppearance::Inline)
            .invalid(self.error.is_some());
        div()
            .flex_1()
            .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    cx.stop_propagation();
                    this.cancel(window, cx);
                }
            }))
            .child(input)
            .children(self.error.clone().and_then(|error| error_text([error])))
    }
}

#[cfg(test)]
mod tests {
    use super::{EditLogic, Step};

    #[test]
    fn commit_cancel_and_settle() {
        let mut edit = EditLogic::new("alpha", true, false, true);
        assert_eq!(edit.commit(), Step::Cancel, "unchanged cancels");

        let mut edit = EditLogic::new("alpha", true, false, true);
        edit.input("   ");
        assert_eq!(edit.commit(), Step::Cancel, "blank cancels");
        assert_eq!(edit.text(), "alpha", "cancel restores the source");
        assert_eq!(
            edit.commit(),
            Step::Ignore,
            "settled ignores the blur after"
        );

        let mut edit = EditLogic::new("alpha", true, false, true);
        edit.input(" beta ");
        assert_eq!(edit.commit(), Step::Commit("beta".into()), "trimmed");
        edit.committed(false);
        assert_eq!(
            edit.commit(),
            Step::Commit("beta".into()),
            "refused stays open"
        );
        edit.committed(true);
        assert_eq!(edit.commit(), Step::Ignore);
        assert_eq!(edit.cancel(), Step::Ignore);
    }

    #[test]
    fn source_push_keeps_an_unsaved_edit() {
        let mut edit = EditLogic::new("alpha", false, true, false);
        edit.set_source("gamma");
        assert_eq!(edit.text(), "gamma");
        edit.input("");
        edit.set_source("delta");
        assert_eq!(edit.text(), "", "dirty text stays");
        assert_eq!(edit.commit(), Step::Commit(String::new()), "blank allowed");
    }
}
