//! Small private parts of the overlay widgets: keyed focus handles, key reads, the close button and
//! the action buttons. Private on purpose: another stream's widget group owns its own buttons.

use gpui::{
    AnyElement, App, FocusHandle, InteractiveElement as _, IntoElement, KeyDownEvent,
    ParentElement as _, Role, SharedString, StatefulInteractiveElement as _, Styled as _, Window,
    div, px,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::{Disableable as _, Sizable as _};

use crate::icon::icon;
use crate::mark::{Widget, mark, text};
use crate::overlay::Callback;
use crate::style::{FocusRing as _, KiraStyle as _};
use crate::tokens::{colours, lengths};

/// The focus handle kept under `key`, one per widget instance.
pub(super) fn focus_handle(
    window: &mut Window,
    cx: &mut App,
    key: impl Into<SharedString>,
) -> FocusHandle {
    window
        .use_keyed_state(key.into(), cx, |_, cx| cx.focus_handle().tab_stop(true))
        .read(cx)
        .clone()
}

/// The key of a key-down with no Ctrl, Alt or Cmd held. Shift passes: it only changes the key text.
pub(super) fn plain_key(event: &KeyDownEvent) -> Option<&str> {
    let m = event.keystroke.modifiers;
    (!m.control && !m.alt && !m.platform).then_some(event.keystroke.key.as_str())
}

/// Presses a focused control on Enter or Space.
pub(super) fn is_press(key: &str) -> bool {
    matches!(key, "enter" | "space")
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) enum Look {
    Plain,
    Primary,
    Danger,
}

impl Look {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Plain => "dialog",
            Self::Primary => "dialog-primary",
            Self::Danger => "dialog-danger",
        }
    }
}

pub(super) struct Action {
    pub testid: SharedString,
    pub label: SharedString,
    pub look: Look,
    pub pending: bool,
    pub disabled: bool,
    pub focus: FocusHandle,
    pub on_click: Option<Callback>,
}

/// A footer button of a dialog or toast.
pub(super) fn action_button(action: Action) -> AnyElement {
    let Action {
        testid,
        label,
        look,
        pending,
        disabled,
        focus,
        on_click,
    } = action;
    let mut button = Button::new(testid.clone())
        .child(text(label.clone()))
        .disabled(disabled || pending)
        .loading(pending)
        .small()
        .track_focus(&focus);
    button = match look {
        Look::Plain => button,
        Look::Primary => button.primary(),
        Look::Danger => button.danger(),
    };
    if let Some(on_click) = on_click {
        let on_key = on_click.clone();
        button = button
            .on_click(move |_, window, cx| on_click(window, cx))
            .on_key_down(move |event, window, cx| {
                if plain_key(event).is_some_and(is_press) {
                    cx.stop_propagation();
                    on_key(window, cx);
                }
            });
    }
    mark(testid, button)
        .focus(&focus)
        .variant(look.name())
        .widget(Widget {
            disabled: disabled || pending,
            role: Some(Role::Button),
            label: Some(label),
            ..Widget::default()
        })
        .into_any_element()
}

/// The header X: a ghost icon button.
pub(super) fn close_button(
    testid: SharedString,
    label: SharedString,
    focus: &FocusHandle,
    on_click: Callback,
) -> AnyElement {
    let on_key = on_click.clone();
    let element = div()
        .id(testid.clone())
        .track_focus(focus)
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
        .child(icon("close"))
        .on_click(move |_, window, cx| on_click(window, cx))
        .on_key_down(move |event, window, cx| {
            if plain_key(event).is_some_and(is_press) {
                cx.stop_propagation();
                on_key(window, cx);
            }
        });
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
