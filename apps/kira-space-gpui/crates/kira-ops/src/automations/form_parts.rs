//! Rows the run file's tabs are built from, and the text boxes that follow the model.

use std::collections::HashMap;

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _,
    SharedString, Styled as _, Subscription, Window, div, px,
};
use gpui_component::input::{InputEvent, InputState, TextareaState};
use kira_ui::forms::form_checkbox;
use kira_ui::mark::{mark, text};
use kira_ui::tokens::{colours, lengths};

use super::file_dialog::FileDialog;

/// What a keystroke writes into the model.
pub(super) type Typed = Box<dyn Fn(&mut FileDialog, String, &mut Context<FileDialog>)>;

struct Held<S> {
    state: Entity<S>,
    /// The model's text at the last sync: only a change of it rewrites the box.
    seen: String,
    _subscription: Subscription,
}

/// The dialog's text boxes, by test id.
#[derive(Default)]
pub(super) struct Boxes {
    lines: HashMap<String, Held<InputState>>,
    areas: HashMap<String, Held<TextareaState>>,
}

impl FileDialog {
    pub(super) fn line(
        &mut self,
        key: &str,
        value: &str,
        typed: Typed,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<InputState> {
        let held = self.boxes.lines.entry(key.to_owned()).or_insert_with(|| {
            let state = cx.new(|cx| InputState::new(window, cx));
            state.update(cx, |s, cx| s.set_value(value.to_owned(), window, cx));
            let held = key.to_owned();
            let subscription = cx.subscribe(&state, move |this, state, event, cx| {
                if matches!(event, InputEvent::Change) {
                    let next = state.read(cx).value().to_string();
                    if let Some(entry) = this.boxes.lines.get_mut(&held) {
                        if entry.seen == next {
                            return;
                        }
                        entry.seen.clone_from(&next);
                    }
                    typed(this, next, cx);
                }
            });
            Held {
                state,
                seen: value.to_owned(),
                _subscription: subscription,
            }
        });
        if held.seen != value {
            value.clone_into(&mut held.seen);
            let next = value.to_owned();
            held.state.update(cx, |s, cx| s.set_value(next, window, cx));
        }
        held.state.clone()
    }

    pub(super) fn area(
        &mut self,
        key: &str,
        value: &str,
        typed: Typed,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<TextareaState> {
        let held = self.boxes.areas.entry(key.to_owned()).or_insert_with(|| {
            let state = cx.new(|cx| TextareaState::new(window, cx));
            state.update(cx, |s, cx| s.set_value(value.to_owned(), window, cx));
            let held = key.to_owned();
            let subscription = cx.subscribe(&state, move |this, state, event, cx| {
                if matches!(event, InputEvent::Change) {
                    let next = state.read(cx).value().to_string();
                    if let Some(entry) = this.boxes.areas.get_mut(&held) {
                        if entry.seen == next {
                            return;
                        }
                        entry.seen.clone_from(&next);
                    }
                    typed(this, next, cx);
                }
            });
            Held {
                state,
                seen: value.to_owned(),
                _subscription: subscription,
            }
        });
        if held.seen != value {
            value.clone_into(&mut held.seen);
            let next = value.to_owned();
            held.state.update(cx, |s, cx| s.set_value(next, window, cx));
        }
        held.state.clone()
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
