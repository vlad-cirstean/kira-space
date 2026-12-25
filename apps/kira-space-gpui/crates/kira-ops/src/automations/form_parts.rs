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
pub(crate) type Typed<H> = Box<dyn Fn(&mut H, String, &mut Context<H>)>;

type Shared<H> = Rc<dyn Fn(&mut H, String, &mut Context<H>)>;

pub(crate) struct Held<S, H> {
    state: Entity<S>,
    /// The model's text at the last sync: only a change of it rewrites the box.
    seen: String,
    /// Replaced each draw: a box keyed by row writes to whatever the row holds now.
    typed: Shared<H>,
    _subscription: Subscription,
}

/// A form's text boxes, by test id.
pub(crate) struct Boxes<H> {
    lines: HashMap<String, Held<InputState, H>>,
    areas: HashMap<String, Held<TextareaState, H>>,
}

impl<H> Default for Boxes<H> {
    fn default() -> Self {
        Self {
            lines: HashMap::new(),
            areas: HashMap::new(),
        }
    }
}

impl<H> Boxes<H> {
    /// What the box under `key` shows.
    pub(crate) fn text(&self, key: &str, cx: &App) -> Option<String> {
        let held = self.lines.get(key)?;
        Some(held.state.read(cx).value().to_string())
    }
}

/// The two kinds of box a form holds.
pub(crate) trait TextBox: EventEmitter<InputEvent> + Sized + 'static {
    fn held<H>(boxes: &mut Boxes<H>) -> &mut HashMap<String, Held<Self, H>>;
    fn empty(window: &mut Window, cx: &mut Context<Self>) -> Self;
    fn shown(&self) -> String;
    fn show(&mut self, value: String, window: &mut Window, cx: &mut Context<Self>);
}

macro_rules! text_box {
    ($state:ty, $map:ident) => {
        impl TextBox for $state {
            fn held<H>(boxes: &mut Boxes<H>) -> &mut HashMap<String, Held<Self, H>> {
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

/// A view holding [`Boxes`].
pub(crate) trait BoxHost: Sized + 'static {
    fn boxes(&mut self) -> &mut Boxes<Self>;

    /// The box under `key`, showing `value` and writing what is typed into `typed`.
    fn boxed<S: TextBox>(
        &mut self,
        key: &str,
        value: &str,
        typed: Typed<Self>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<S> {
        let typed: Shared<Self> = Rc::from(typed);
        let first = typed.clone();
        let held = S::held(self.boxes())
            .entry(key.to_owned())
            .or_insert_with(|| {
                let state = cx.new(|cx| S::empty(window, cx));
                state.update(cx, |s, cx| s.show(value.to_owned(), window, cx));
                let held = key.to_owned();
                let subscription =
                    cx.subscribe(&state, move |this: &mut Self, state, event, cx| {
                        if matches!(event, InputEvent::Change) {
                            let next = state.read(cx).shown();
                            let Some(entry) = S::held(this.boxes()).get_mut(&held) else {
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

    fn line(
        &mut self,
        key: &str,
        value: &str,
        typed: Typed<Self>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<InputState> {
        self.boxed(key, value, typed, window, cx)
    }

    fn area(
        &mut self,
        key: &str,
        value: &str,
        typed: Typed<Self>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<TextareaState> {
        self.boxed(key, value, typed, window, cx)
    }
}

impl BoxHost for FileDialog {
    fn boxes(&mut self) -> &mut Boxes<Self> {
        &mut self.boxes
    }
}

impl FileDialog {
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

pub(crate) fn column() -> gpui::Div {
    div().flex().flex_col().gap(px(lengths::S_3))
}

pub(crate) fn row() -> gpui::Div {
    div().flex().items_center().gap(px(lengths::S_2))
}

pub(crate) fn field(label: String, control: impl IntoElement) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .gap(px(lengths::S_1))
        .child(text(label))
        .child(control)
}

pub(crate) fn hint(words: String) -> gpui::Div {
    div()
        .text_color(colours::FG_MUTED.hsla())
        .child(text(words))
}

pub(crate) fn error_line(testid: impl Into<SharedString>, words: String) -> AnyElement {
    mark(
        testid,
        div().text_color(colours::ERROR.hsla()).child(text(words)),
    )
    .into_any_element()
}
