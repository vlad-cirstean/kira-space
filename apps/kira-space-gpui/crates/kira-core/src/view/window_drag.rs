//! A title bar that moves its window once a press becomes a drag, so a click stays a click.

use gpui::{
    App, ElementId, InteractiveElement, MouseButton, MouseDownEvent, MouseMoveEvent, SharedString,
    Window,
};

/// Adds the press, drag and double-click behaviour of a title bar to `bar`, keyed by `key`.
pub fn window_drag<E: InteractiveElement>(
    bar: E,
    key: impl Into<SharedString>,
    window: &mut Window,
    cx: &mut App,
) -> E {
    let pressed = window.use_keyed_state(
        ElementId::Name(format!("{}-drag", key.into()).into()),
        cx,
        |_, _| false,
    );
    let (down, up, moved) = (pressed.clone(), pressed.clone(), pressed);
    bar.on_mouse_down(
        MouseButton::Left,
        move |event: &MouseDownEvent, window, cx| {
            down.update(cx, |held, _| *held = event.click_count == 1);
            window.blur(cx);
            if event.click_count == 2 {
                window.titlebar_double_click();
            }
        },
    )
    .on_mouse_up(MouseButton::Left, move |_, _, cx| {
        up.update(cx, |held, _| *held = false);
    })
    .on_mouse_move(move |event: &MouseMoveEvent, window, cx| {
        let held = event.pressed_button == Some(MouseButton::Left);
        if moved.update(cx, |pressed, _| std::mem::take(pressed)) && held {
            window.start_window_move();
        }
    })
}
