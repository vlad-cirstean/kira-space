//! Mod+Enter and Mod+Backspace of a prompt. One physical press answers once: a key held a moment
//! too long must not answer what takes the answered item's place.

use gpui::{
    App, Div, Global, InteractiveElement as _, KeyDownEvent, KeyUpEvent, Keystroke, Modifiers,
    ModifiersChangedEvent, Window,
};

/// Key contexts whose focus counts as typing.
const TEXT_SURFACES: [&str; 2] = ["Input", "Terminal"];

pub fn in_text_surface(window: &Window) -> bool {
    window
        .context_stack()
        .iter()
        .any(|context| TEXT_SURFACES.iter().any(|name| context.contains(name)))
}

/// A chord answered and its key not seen released. One keyboard, so one for the app: the next
/// prompt may be another view.
#[derive(Default)]
struct Latch {
    spent: bool,
}

impl Global for Latch {}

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

fn release(cx: &mut App) {
    cx.default_global::<Latch>().spent = false;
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
        // X11 sends a repeat as a new press without `is_held`, and no release before it.
        if event.is_held || cx.default_global::<Latch>().spent {
            return;
        }
        // macOS sends no release while Cmd is down, and marks its repeats.
        cx.default_global::<Latch>().spent = !cfg!(target_os = "macos");
        answer(approve, window, cx);
    })
    .on_key_up(|event: &KeyUpEvent, _, cx| {
        if matches!(event.keystroke.key.as_str(), "enter" | "backspace") {
            release(cx);
        }
    })
    .on_modifiers_changed(|event: &ModifiersChangedEvent, _, cx| {
        if !event.modifiers.secondary(cx) {
            release(cx);
        }
    })
}
