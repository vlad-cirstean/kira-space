//! Small private parts of the overlay widgets: key reads, the close button and the dialog and toast
//! footer buttons, over the `controls` button and press seam.

use gpui::{AnyElement, FocusHandle, IntoElement, KeyDownEvent, SharedString};

use crate::controls::{self, ButtonSize, ButtonVariant};
use crate::overlay::Callback;
use crate::overlay::tooltip::TooltipCard;

/// The key of a key-down with no Ctrl, Alt or Cmd held. Shift passes: it only changes the key text.
pub(super) fn plain_key(event: &KeyDownEvent) -> Option<&str> {
    let m = event.keystroke.modifiers;
    (!m.control && !m.alt && !m.platform).then_some(event.keystroke.key.as_str())
}

pub(super) struct Action {
    pub testid: SharedString,
    pub label: SharedString,
    pub variant: ButtonVariant,
    pub pending: bool,
    pub disabled: bool,
    /// Set where one test id repeats on screen.
    pub focus_key: Option<SharedString>,
    /// Set where the dialog focuses this button itself.
    pub focus: Option<FocusHandle>,
    pub on_click: Option<Callback>,
}

/// A footer button of a dialog or toast.
pub(super) fn action_button(action: Action) -> AnyElement {
    let Action {
        testid,
        label,
        variant,
        pending,
        disabled,
        focus_key,
        focus,
        on_click,
    } = action;
    let dialog = matches!(
        variant,
        ButtonVariant::Dialog | ButtonVariant::DialogPrimary | ButtonVariant::DialogDanger
    );
    let mut button = controls::action_button(testid)
        .size(if dialog {
            ButtonSize::KiraLg
        } else {
            ButtonSize::Kira
        })
        .label(label)
        .variant(variant)
        .pending(pending)
        .disabled(disabled);
    if let Some(key) = focus_key {
        button = button.focus_key(key);
    }
    if let Some(focus) = focus {
        button = button.focus_handle(&focus);
    }
    if let Some(on_click) = on_click {
        button = button.on_press(move |window, cx| on_click(window, cx));
    }
    button.into_any_element()
}

/// The header X: a ghost icon button, with `card` under the pointer and keyboard focus.
pub(super) fn close_button(
    testid: SharedString,
    label: SharedString,
    focus: &FocusHandle,
    on_click: Callback,
    card: Option<TooltipCard>,
    ring: bool,
) -> AnyElement {
    let mut button = controls::action_button(testid)
        .name(label)
        .icon("close")
        .variant(ButtonVariant::Ghost)
        .size(ButtonSize::IconSm)
        .focus_handle(focus)
        .ring(ring)
        .data("dialog-dismiss", "true")
        .on_press(move |window, cx| on_click(window, cx));
    if let Some(card) = card {
        button = button.tooltip(card);
    }
    button.into_any_element()
}
