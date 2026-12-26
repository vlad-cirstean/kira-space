//! The handle on a column's right edge: a drag, or arrow keys while it holds the focus.

use gpui::{
    App, AppContext as _, Div, ElementId, Empty, FocusHandle, InteractiveElement as _,
    KeyDownEvent, Role, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _,
    Window, div,
};

use crate::scale::Space;
use crate::tokens::colours;

/// A key on a [`resize_grip`]: the two arrows, then the keys that take a bound.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GripKey {
    Left,
    Right,
    Home,
    End,
}

/// A grip for a `relative` head cell, named `label`. A drag carries `drag` to the host's
/// `on_drag_move`. Arrows, Home and End reach `on_key`; the host owns the step and the bounds.
/// `focus` needs `tab_stop(true)`.
pub fn resize_grip<T: Clone + 'static>(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    focus: &FocusHandle,
    drag: T,
    on_key: impl Fn(GripKey, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    div()
        .id(id)
        .role(Role::Splitter)
        .aria_label(label.into())
        .absolute()
        .top_0()
        .bottom_0()
        .right_0()
        .w(Space::S3.px())
        .cursor_col_resize()
        .track_focus(focus)
        .focus_visible(|style| style.bg(colours::FOCUS.hsla()))
        .on_drag(drag, |_, _, _, cx| cx.new(|_| Empty))
        .on_key_down(move |event: &KeyDownEvent, window, cx| {
            let key = &event.keystroke;
            let pressed = match key.key.as_str() {
                "right" => GripKey::Right,
                "left" => GripKey::Left,
                "home" => GripKey::Home,
                "end" => GripKey::End,
                _ => return,
            };
            if key.modifiers.modified() {
                return;
            }
            cx.stop_propagation();
            on_key(pressed, window, cx);
        })
}
