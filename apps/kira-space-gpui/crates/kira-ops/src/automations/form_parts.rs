//! Rows the run file's tabs are built from, and the text boxes that follow the model.

use std::collections::HashMap;
use std::rc::Rc;

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, EventEmitter, IntoElement,
    ParentElement as _, SharedString, Styled as _, Subscription, Window, div, px,
};
use gpui_component::input::{InputEvent, InputState, TextareaState};
use kira_ui::forms::form_checkbox;
use kira_ui::mark::{mark, text};
use kira_ui::tokens::{colours, lengths};

use super::file_dialog::FileDialog;

/// What a keystroke writes into the model.
pub(super) type Typed = Box<dyn Fn(&mut FileDialog, String, &mut Context<FileDialog>)>;

type Shared = Rc<dyn Fn(&mut FileDialog, String, &mut Context<FileDialog>)>;

pub(super) struct Held<S> {
    state: Entity<S>,
    /// The model's text at the last sync: only a change of it rewrites the box.
    seen: String,
    /// Replaced each draw: a box keyed by row writes to whatever the row holds now.
    typed: Shared,
    _subscription: Subscription,
}

/// The dialog's text boxes, by test id.
#[derive(Default)]
pub(super) struct Boxes {
    lines: HashMap<String, Held<InputState>>,
    areas: HashMap<String, Held<TextareaState>>,
}

impl Boxes {
    /// What the box under `key` shows.
    pub(super) fn text(&self, key: &str, cx: &App) -> Option<String> {
        let held = self.lines.get(key)?;
        Some(held.state.read(cx).value().to_string())
    }
}

/// The two kinds of box a run file's tabs hold.
pub(super) trait TextBox: EventEmitter<InputEvent> + Sized + 'static {
    fn held(boxes: &mut Boxes) -> &mut HashMap<String, Held<Self>>;
    fn empty(window: &mut Window, cx: &mut Context<Self>) -> Self;
    fn shown(&self) -> String;
    fn show(&mut self, value: String, window: &mut Window, cx: &mut Context<Self>);
}

macro_rules! text_box {
    ($state:ty, $map:ident) => {
        impl TextBox for $state {
            fn held(boxes: &mut Boxes) -> &mut HashMap<String, Held<Self>> {
                &mut boxes.$map
            }

            fn empty(window: &mut Window, cx: &mut Context<Self>) -> Self {
                Self::new(window, cx)
            }

            fn shown(&self) -> String {
                self.value().to_string()
            }

            fn show(&mut self, value: String, window: &mut Window, cx: &mut Context<Self>) {
                self.set_value(value, window, cx);
            }
        }
    };
}

text_box!(InputState, lines);
text_box!(TextareaState, areas);

impl FileDialog {
    /// The box under `key`, showing `value` and writing what is typed into `typed`.
    fn boxed<S: TextBox>(
        &mut self,
        key: &str,
        value: &str,
        typed: Typed,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<S> {
        let typed: Shared = Rc::from(typed);
        let first = typed.clone();
        let held = S::held(&mut self.boxes)
            .entry(key.to_owned())
            .or_insert_with(|| {
                let state = cx.new(|cx| S::empty(window, cx));
                state.update(cx, |s, cx| s.show(value.to_owned(), window, cx));
                let held = key.to_owned();
                let subscription = cx.subscribe(&state, move |this, state, event, cx| {
                    if matches!(event, InputEvent::Change) {
                        let next = state.read(cx).shown();
                        let Some(entry) = S::held(&mut this.boxes).get_mut(&held) else {
                            return;
                        };
                        if entry.seen == next {
                            return;
                        }
                        entry.seen.clone_from(&next);
                        let typed = entry.typed.clone();
                        typed(this, next, cx);
                    }
                });
                Held {
                    state,
                    seen: value.to_owned(),
                    typed: first,
                    _subscription: subscription,
                }
            });
        held.typed = typed;
        if held.seen != value {
            value.clone_into(&mut held.seen);
            let next = value.to_owned();
            held.state.update(cx, |s, cx| s.show(next, window, cx));
        }
        held.state.clone()
    }

    pub(super) fn line(
        &mut self,
        key: &str,
        value: &str,
        typed: Typed,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<InputState> {
        self.boxed(key, value, typed, window, cx)
    }

    pub(super) fn area(
        &mut self,
        key: &str,
        value: &str,
        typed: Typed,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<TextareaState> {
        self.boxed(key, value, typed, window, cx)
    }

    /// A checkbox that writes its new state.
    pub(super) fn check(
        testid: impl Into<SharedString>,
        label: impl Into<SharedString>,
        checked: bool,
        disabled: bool,
        set: impl Fn(&mut Self, bool, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let weak = cx.weak_entity();
        form_checkbox(testid, label)
            .checked(checked)
            .disabled(disabled)
            .on_change(move |checked, _, cx: &mut App| {
                weak.update(cx, |this, cx| set(this, checked, cx)).ok();
            })
            .into_any_element()
    }
}

pub(super) fn column() -> gpui::Div {
    div().flex().flex_col().gap(px(lengths::S_3))
}

pub(super) fn row() -> gpui::Div {
    div().flex().items_center().gap(px(lengths::S_2))
}

pub(super) fn field(label: String, control: impl IntoElement) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .gap(px(lengths::S_1))
        .child(text(label))
        .child(control)
}

pub(super) fn hint(words: String) -> gpui::Div {
    div()
        .text_color(colours::FG_MUTED.hsla())
        .child(text(words))
}

pub(super) fn error_line(testid: impl Into<SharedString>, words: String) -> AnyElement {
    mark(
        testid,
        div().text_color(colours::ERROR.hsla()).child(text(words)),
    )
    .into_any_element()
}
