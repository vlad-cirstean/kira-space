//! The press seam of every clickable control: click, Enter and Space, one handler.

use std::rc::Rc;

use gpui::{
    App, Div, ElementId, FocusHandle, InteractiveElement as _, KeyDownEvent, SharedString,
    Stateful, StatefulInteractiveElement as _, Window, div,
};

/// What a press runs.
pub type Press = Rc<dyn Fn(&mut Window, &mut App)>;

/// The focus handle kept for `id` across frames; a tab stop.
///
/// Keyed by `id` under the caller's element id stack, so two callers at different depths hold two
/// handles. To focus another element, pass it this handle instead of looking the id up again.
pub fn focus_for(id: &SharedString, window: &mut Window, cx: &mut App) -> FocusHandle {
    window
        .use_keyed_state(id.clone(), cx, |_, cx| cx.focus_handle().tab_stop(true))
        .read(cx)
        .clone()
}

/// An element that takes focus and presses on click, Enter or Space. A disabled one does neither.
pub fn pressable(
    id: impl Into<ElementId>,
    focus: &FocusHandle,
    disabled: bool,
    on_press: Option<Press>,
) -> Stateful<Div> {
    let el = div().id(id);
    if disabled {
        return el;
    }
    let el = el.track_focus(focus);
    let Some(press) = on_press else { return el };
    let on_click = press.clone();
    el.on_click(move |_, window, cx| on_click(window, cx))
        .on_key_down(move |event: &KeyDownEvent, window, cx| {
            if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                cx.stop_propagation();
                press(window, cx);
            }
        })
}
