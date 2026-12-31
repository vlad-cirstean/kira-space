//! The text prompt: one input in a small dialog with Cancel and Save. Enter submits, Escape closes,
//! and focus opens on the input. Once the text differs, a press outside no longer closes it.

use gpui::{
    App, Entity, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce,
    SharedString, Window,
};
use gpui_component::input::InputState;

use crate::controls::ButtonVariant;
use crate::forms::{form_input, pair_wrapping};
use crate::overlay::{
    Callback,
    dialog::{DialogSize, dialog},
    parts::{Action, action_button},
};
use crate::setters::setters;

#[derive(IntoElement)]
pub struct TextPrompt {
    title: SharedString,
    input: Entity<InputState>,
    cancel_label: SharedString,
    submit_label: SharedString,
    close_label: SharedString,
    /// `None` until a host that holds its slot says.
    top: Option<bool>,
    inline: bool,
    on_submit: Option<Callback>,
    on_close: Option<Callback>,
}

/// A prompt over the host's `InputState`. The labels are resolved copy.
pub fn text_prompt(
    title: impl Into<SharedString>,
    input: &Entity<InputState>,
    cancel_label: impl Into<SharedString>,
    submit_label: impl Into<SharedString>,
    close_label: impl Into<SharedString>,
) -> TextPrompt {
    TextPrompt {
        title: title.into(),
        input: input.clone(),
        cancel_label: cancel_label.into(),
        submit_label: submit_label.into(),
        close_label: close_label.into(),
        top: None,
        inline: false,
        on_submit: None,
        on_close: None,
    }
}

setters!(TextPrompt {
    inline: val(bool),
    on_submit: cb,
    on_close: cb,
});

impl TextPrompt {
    /// See [`Dialog::top`](crate::overlay::Dialog::top).
    #[must_use]
    pub fn top(mut self, top: bool) -> Self {
        self.top = Some(top);
        self
    }
}

const ID: &str = "text-prompt";

impl RenderOnce for TextPrompt {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let input_focus = self.input.read(cx).presentation().focus_handle().clone();
        let first = window.use_keyed_state((ID, self.input.entity_id()), cx, |_, cx| {
            self.input.read(cx).value()
        });
        let dirty = *first.read(cx) != self.input.read(cx).value();
        let submit = self.on_submit;
        let enter = submit.clone();

        let mut dialog = dialog(ID, self.title.clone(), self.close_label)
            .size(DialogSize::Sm)
            .inline(self.inline)
            .dirty(dirty)
            .initial_focus(&input_focus);
        if let Some(top) = self.top {
            dialog = dialog.top(top);
        }
        if let Some(close) = self.on_close.clone() {
            dialog = dialog.on_close(move |window, cx| close(window, cx));
        }
        let field = gpui::div()
            .on_key_down(move |event, window, cx| {
                if event.keystroke.key == "enter"
                    && !event.is_held
                    && let Some(submit) = &enter
                {
                    cx.stop_propagation();
                    submit(window, cx);
                }
            })
            .child(pair_wrapping(
                &self.input,
                form_input(format!("{ID}-input"), &self.input).label(self.title),
            ));
        dialog
            .body(field)
            .footer(action_button(Action {
                testid: format!("{ID}-cancel").into(),
                label: self.cancel_label,
                variant: ButtonVariant::Dialog,
                pending: false,
                disabled: false,
                focus_key: None,
                focus: None,
                on_click: self.on_close,
            }))
            .footer(action_button(Action {
                testid: format!("{ID}-ok").into(),
                label: self.submit_label,
                variant: ButtonVariant::DialogPrimary,
                pending: false,
                disabled: false,
                focus_key: None,
                focus: None,
                on_click: submit,
            }))
    }
}
