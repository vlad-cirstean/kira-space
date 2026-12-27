//! Mod+Enter and Mod+Backspace of a prompt. One physical press answers once: a key held a moment
//! too long must not answer what takes the answered item's place. `chord_latch` holds the press.

use gpui::{App, Div, InteractiveElement as _, KeyDownEvent, Keystroke, Modifiers, Window};
use kira_ui::overlay::chord_latch::take_key;

/// Key contexts whose focus counts as typing.
const TEXT_SURFACES: [&str; 2] = ["Input", "Terminal"];

pub fn in_text_surface(window: &Window) -> bool {
    window
        .context_stack()
        .iter()
        .any(|context| TEXT_SURFACES.iter().any(|name| context.contains(name)))
}

/// Approve or deny, for the exact chord alone.
fn answers(key: &Keystroke, cx: &App) -> Option<bool> {
    if key.modifiers != Modifiers::secondary_key(cx) {
        return None;
    }
    match key.key.as_str() {
        "enter" => Some(true),
        "backspace" => Some(false),
        _ => None,
    }
}

/// Answers the prompt drawn under `root` by its chords.
pub fn chorded(root: Div, answer: impl Fn(bool, &mut Window, &mut App) + 'static) -> Div {
    root.on_key_down(move |event: &KeyDownEvent, window, cx| {
        let Some(approve) = answers(&event.keystroke, cx) else {
            return;
        };
        // Delete-word in a typed value.
        if !approve && in_text_surface(window) {
            return;
        }
        cx.stop_propagation();
        if take_key(event.is_held, cx) {
            answer(approve, window, cx);
        }
    })
}
