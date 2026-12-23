//! The text prompt: one input in a small dialog with Cancel and Save. Enter submits, Escape closes,
//! and focus opens on the input.

use std::rc::Rc;

use gpui::{
    App, Entity, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce,
    SharedString, Window,
};
use gpui_component::input::InputState;

use crate::controls::ButtonVariant;
use crate::overlay::Callback;
use crate::overlay::dialog::{DialogSize, dialog};
use crate::overlay::parts::{Action, action_button};
use crate::widgets::text_input;

#[derive(IntoElement)]
pub struct TextPrompt {
    title: SharedString,
    input: Entity<InputState>,
    cancel_label: SharedString,
    submit_label: SharedString,
    close_label: SharedString,
    top: bool,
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
        top: true,
        inline: false,
        on_submit: None,
        on_close: None,
    }
}

impl TextPrompt {
    #[must_use]
    pub fn top(mut self, on: bool) -> Self {
        self.top = on;
        self
    }

    #[must_use]
    pub fn inline(mut self, on: bool) -> Self {
        self.inline = on;
        self
    }

    #[must_use]
    pub fn on_submit(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_submit = Some(Rc::new(f));
        self
    }

    #[must_use]
    pub fn on_close(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_close = Some(Rc::new(f));
        self
    }
}

const ID: &str = "text-prompt";

impl RenderOnce for TextPrompt {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let input_focus = self.input.read(cx).presentation().focus_handle().clone();
        let submit = self.on_submit;
        let enter = submit.clone();

        let mut dialog = dialog(ID, self.title.clone(), self.close_label)
            .size(DialogSize::Sm)
            .top(self.top)
            .inline(self.inline)
            .initial_focus(&input_focus);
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
            .child(text_input(format!("{ID}-input"), &self.input).label(self.title));
        dialog
            .body(field)
            .footer(action_button(Action {
                testid: format!("{ID}-cancel").into(),
                label: self.cancel_label,
                variant: ButtonVariant::Dialog,
                pending: false,
                disabled: false,
                focus_key: None,
                on_click: self.on_close,
            }))
            .footer(action_button(Action {
                testid: format!("{ID}-ok").into(),
                label: self.submit_label,
                variant: ButtonVariant::DialogPrimary,
                pending: false,
                disabled: false,
                focus_key: None,
                on_click: submit,
            }))
    }
}
