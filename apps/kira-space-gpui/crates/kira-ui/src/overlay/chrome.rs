//! What every layer does on its first render: remember it opened and take the focus once.

use gpui::{App, FocusHandle, SharedString, Window};

use crate::controls::focus_for;

/// Marks the layer open; returns whether it already was, so a layer acts on its first render only.
pub(super) fn was_open(testid: &SharedString, window: &mut Window, cx: &mut App) -> bool {
    let opened = window.use_keyed_state(
        SharedString::from(format!("{testid}:opened")),
        cx,
        |_, _| false,
    );
    let was = *opened.read(cx);
    if !was {
        opened.update(cx, |opened, _| *opened = true);
    }
    was
}

/// [`open_focus`] for a layer whose body takes the keyboard: the layer takes it only when the
/// first draw left nothing in it focused, so Escape still reaches it.
pub(super) fn open_focus_if_empty(
    testid: &SharedString,
    window: &mut Window,
    cx: &mut App,
) -> FocusHandle {
    let focus = focus_for(&SharedString::from(format!("{testid}:focus")), window, cx);
    if !was_open(testid, window, cx) {
        let target = focus.clone();
        window.defer(cx, move |window, cx| {
            if !target.contains_focused(window, cx) {
                window.focus(&target, cx);
            }
        });
    }
    focus
}

/// The layer's focus handle; `take` moves the focus to it on the first render.
pub(super) fn open_focus(
    testid: &SharedString,
    take: bool,
    window: &mut Window,
    cx: &mut App,
) -> FocusHandle {
    let focus = focus_for(&SharedString::from(format!("{testid}:focus")), window, cx);
    if !was_open(testid, window, cx) && take {
        let target = focus.clone();
        window.defer(cx, move |window, cx| window.focus(&target, cx));
    }
    focus
}
