//! The handle on a column's right edge: a drag, or arrow keys while it holds the focus.

use gpui::{
    App, AppContext as _, Div, ElementId, Empty, FocusHandle, InteractiveElement as _,
    KeyDownEvent, Role, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _,
    Window, div,
};

use crate::scale::{COLUMN_KEY_STEP, Space};
use crate::tokens::colours;

/// A grip for a `relative` head cell, named `label`. A drag carries `drag` to the host's
/// `on_drag_move`. Right and Left give `on_step` one step more or less; Home gives a step past any
/// floor, which the host holds the width to. `focus` needs `tab_stop(true)`.
pub fn resize_grip<T: Clone + 'static>(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    focus: &FocusHandle,
    drag: T,
    on_step: impl Fn(f32, &mut Window, &mut App) + 'static,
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
            let step = match key.key.as_str() {
                "right" => COLUMN_KEY_STEP,
                "left" => -COLUMN_KEY_STEP,
                "home" => f32::MIN,
                _ => return,
            };
            if key.modifiers.modified() {
                return;
            }
            cx.stop_propagation();
            on_step(step, window, cx);
        })
}
