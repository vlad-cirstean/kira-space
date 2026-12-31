//! Inline row-name editing: Enter and blur commit, Escape cancels, as does a blank or unchanged
//! name. A commit runs as a task: the field is read-only meanwhile, and a refusal keeps it open
//! with its error.

use gpui::{
    App, AppContext as _, Context, Entity, EventEmitter, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, Styled as _, Subscription, Task, Window, div,
};
use gpui_base::input::InputBaseState;
use gpui_component::input::{Enter, InputEvent, InputModeKind, InputState, TextareaState};

use super::input::{
    InputAppearance, InputSize, error_text, form_input, form_textarea, sync_placeholder,
};

/// The lines a wrapping field grows to before it scrolls.
const WRAP_ROWS: usize = 6;

enum Editor {
    Line(Entity<InputState>),
    Area(Entity<TextareaState>),
}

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
    /// A commit is in flight; no second one starts.
    pending: bool,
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
            pending: false,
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
        self.pending = false;
        self.text = self.source.clone();
        self.dirty = false;
        Step::Cancel
    }

    pub fn commit(&mut self) -> Step {
        if self.settled || self.pending {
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
        let next = next.to_owned();
        self.pending = true;
        Step::Commit(next)
    }

    pub fn is_pending(&self) -> bool {
        self.pending
    }

    /// A typed change that no commit has taken: closing now would drop it.
    pub fn is_changed(&self) -> bool {
        let next = if self.trim {
            self.text.trim()
        } else {
            &self.text
        };
        self.dirty && !self.pending && !self.settled && next != self.source
    }

    /// The owner took (`true`) or refused the committed text.
    pub fn committed(&mut self, accepted: bool) {
        self.pending = false;
        if accepted {
            self.settled = self.once;
            self.dirty = false;
        }
    }
}

type Commit = Box<dyn Fn(&str, &mut Window, &mut App) -> Task<Result<(), SharedString>>>;
type Cancel = Box<dyn Fn(&mut Window, &mut App)>;

pub struct InlineEdit {
    testid: SharedString,
    label: SharedString,
    state: Editor,
    logic: EditLogic,
    error: Option<SharedString>,
    /// Numbers the commits, so a result outlived by a cancel is dropped.
    attempt: u64,
    strong: bool,
    commits_on_blur: bool,
    on_commit: Commit,
    on_cancel: Cancel,
    _subscription: Subscription,
}

impl InlineEdit {
    /// A field over `name`; `label` is its accessible name. `on_commit` persists the text and
    /// resolves to the refusal, if any. It settles once, trims and takes no blank text; see the
    /// setters.
    pub fn new(
        testid: impl Into<SharedString>,
        label: impl Into<SharedString>,
        name: &str,
        on_commit: impl Fn(&str, &mut Window, &mut App) -> Task<Result<(), SharedString>> + 'static,
        on_cancel: impl Fn(&mut Window, &mut App) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let state = cx.new(|cx| InputState::new(window, cx).default_value(name.to_owned()));
        let subscription = Self::follow(&state, window, cx);
        Self {
            testid: testid.into(),
            label: label.into(),
            state: Editor::Line(state),
            logic: EditLogic::new(name, true, false, true),
            error: None,
            attempt: 0,
            strong: false,
            commits_on_blur: true,
            on_commit: Box::new(on_commit),
            on_cancel: Box::new(on_cancel),
            _subscription: subscription,
        }
    }

    fn follow<M: InputModeKind>(
        state: &Entity<InputBaseState<M>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Subscription
    where
        InputBaseState<M>: EventEmitter<InputEvent>,
    {
        cx.subscribe_in(
            state,
            window,
            |this, state, event, window, cx| match event {
                InputEvent::Change => {
                    let value = state.read(cx).value();
                    this.logic.input(value.to_string());
                }
                InputEvent::PressEnter { .. } => this.commit(window, cx),
                InputEvent::Blur if this.commits_on_blur => this.commit(window, cx),
                InputEvent::Blur | InputEvent::Focus => {}
            },
        )
    }

    /// Long text takes more lines instead of scrolling out of its box; Enter still commits.
    pub fn wrapping(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.logic.text().to_string();
        let state = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(1, WRAP_ROWS)
                .submit_on_enter(true)
                .default_value(text)
        });
        self._subscription = Self::follow(&state, window, cx);
        self.state = Editor::Area(state);
    }

    /// Whether the field closes after its first commit or cancel. Off for a settings field.
    #[must_use]
    pub fn once(mut self, once: bool) -> Self {
        self.logic.once = once;
        self
    }

    /// Off keeps the text as typed: a secret.
    #[must_use]
    pub fn trim(mut self, trim: bool) -> Self {
        self.logic.trim = trim;
        self
    }

    /// Whether a blank commit is valid; otherwise blank cancels.
    #[must_use]
    pub fn allow_empty(mut self, allow: bool) -> Self {
        self.logic.allow_empty = allow;
        self
    }

    /// Off where its host asks before dropping a change: only Enter commits.
    #[must_use]
    pub fn commits_on_blur(mut self, commits: bool) -> Self {
        self.commits_on_blur = commits;
        self
    }

    /// A record's title: larger, medium weight.
    #[must_use]
    pub fn strong(mut self) -> Self {
        self.strong = true;
        self
    }

    pub fn is_pending(&self) -> bool {
        self.logic.is_pending()
    }

    pub fn is_changed(&self) -> bool {
        self.logic.is_changed()
    }

    /// Follows the stored value and its placeholder; an unsaved edit stays.
    pub fn sync(
        &mut self,
        source: &str,
        placeholder: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match &self.state {
            Editor::Line(state) => sync_placeholder(state, placeholder, window, cx),
            Editor::Area(state) => sync_placeholder(state, placeholder, window, cx),
        }
        let held = self.logic.text().to_string();
        self.logic.set_source(source);
        if self.logic.text() != held {
            self.show(window, cx);
        }
    }

    fn show(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.logic.text().to_string();
        match &self.state {
            Editor::Line(state) => {
                state.update(cx, |state, cx| state.set_value(text, window, cx));
            }
            Editor::Area(state) => {
                state.update(cx, |state, cx| state.set_value(text, window, cx));
            }
        }
    }

    /// Focuses the field with its whole text selected, as a rename opens.
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        match &self.state {
            Editor::Line(state) => state.update(cx, |state, cx| {
                state.focus(window, cx);
                state.select_all(window, cx);
            }),
            Editor::Area(state) => state.update(cx, |state, cx| {
                state.focus(window, cx);
                state.select_all(window, cx);
            }),
        }
    }

    pub fn commit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.logic.commit() {
            Step::Commit(text) => {
                self.attempt += 1;
                let attempt = self.attempt;
                let work = (self.on_commit)(&text, window, cx);
                // Detached: a host that drops the editor must not abort the write.
                cx.spawn(async move |this, cx| {
                    let result = work.await;
                    this.update(cx, |this, cx| {
                        if this.attempt == attempt && this.logic.is_pending() {
                            this.logic.committed(result.is_ok());
                            this.error = result.err();
                            cx.notify();
                        }
                    })
                    .ok();
                })
                .detach();
            }
            Step::Cancel => (self.on_cancel)(window, cx),
            Step::Ignore => {}
        }
        cx.notify();
    }

    pub fn cancel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.logic.cancel() == Step::Cancel {
            self.error = None;
            self.show(window, cx);
            (self.on_cancel)(window, cx);
        }
        cx.notify();
    }
}

impl Render for InlineEdit {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let invalid = self.error.is_some();
        let pending = self.logic.is_pending();
        let input = match &self.state {
            Editor::Line(state) => {
                let input = form_input(self.testid.clone(), state)
                    .label(self.label.clone())
                    .size(InputSize::Kira)
                    .appearance(InputAppearance::Inline)
                    .invalid(invalid)
                    .readonly(pending);
                let input = if self.strong { input.strong() } else { input };
                input.into_any_element()
            }
            Editor::Area(state) => form_textarea(self.testid.clone(), state)
                .label(self.label.clone())
                .size(InputSize::Fluid)
                .appearance(InputAppearance::Inline)
                .invalid(invalid)
                .readonly(pending)
                .into_any_element(),
        };
        div()
            .flex_1()
            .min_w_0()
            // Shift+Enter would break the line of a box that only wraps.
            .capture_action(|action: &Enter, _, cx| {
                if action.shift {
                    cx.stop_propagation();
                }
            })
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
        assert_eq!(edit.commit(), Step::Ignore, "one commit at a time");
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
