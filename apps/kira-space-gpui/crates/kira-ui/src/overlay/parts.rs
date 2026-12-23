//! Small private parts of the overlay widgets: key reads, the close button and the dialog and toast
//! footer buttons, over the `controls` button and press seam.

use gpui::{
    AnyElement, FocusHandle, InteractiveElement as _, IntoElement, KeyDownEvent,
    ParentElement as _, Role, SharedString, Styled as _, px,
};

use crate::controls::{self, ButtonVariant, pressable};
use crate::icon::icon;
use crate::mark::{Widget, mark};
use crate::overlay::Callback;
use crate::style::{FocusRing as _, KiraStyle as _};
use crate::tokens::{colours, lengths};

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
    let mut button = controls::action_button(testid)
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

/// The header X: a ghost icon button.
pub(super) fn close_button(
    testid: SharedString,
    label: SharedString,
    focus: &FocusHandle,
    on_click: Callback,
) -> AnyElement {
    let element = pressable(testid.clone(), focus, false, Some(on_click))
        .flex()
        .items_center()
        .justify_center()
        .size(px(lengths::CONTROL_H))
        .flex_none()
        .radius_sm()
        .cursor_pointer()
        .text_color(colours::FG_MUTED.hsla())
        .hover(|style| style.bg(colours::BG_INPUT.hsla()))
        .focus_ring()
        .child(icon("close"));
    mark(testid, element)
        .focus(focus)
        .data("dialog-dismiss", "true")
        .widget(Widget {
            role: Some(Role::Button),
            label: Some(label),
            ..Widget::default()
        })
        .into_any_element()
}
