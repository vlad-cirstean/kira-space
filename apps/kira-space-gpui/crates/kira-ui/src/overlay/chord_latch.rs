//! One physical press of a submit or answer chord is taken once, app wide: what takes the answered
//! surface's place must not take the same press.

use gpui::{
    AnyView, App, Context, Global, InteractiveElement as _, IntoElement, KeyUpEvent,
    ModifiersChangedEvent, ParentElement as _, Render, Styled as _, Window, div,
};

/// A chord taken and its key not seen released.
#[derive(Default)]
struct Latch {
    spent: bool,
}

impl Global for Latch {}

/// Takes a key press: false for a repeat, and while an earlier chord is not released.
pub fn take_key(held: bool, cx: &mut App) -> bool {
    // X11 sends a repeat as a new press without `is_held`, and no release before it.
    if held || cx.default_global::<Latch>().spent {
        return false;
    }
    // macOS sends no release while Cmd is down, and marks its repeats.
    cx.default_global::<Latch>().spent = !cfg!(target_os = "macos");
    true
}

/// [`take_key`] for a chord that arrives as an action, which does not say whether the key is held.
pub fn take_action(cx: &mut App) -> bool {
    !std::mem::replace(&mut cx.default_global::<Latch>().spent, true)
}

fn release(cx: &mut App) {
    cx.default_global::<Latch>().spent = false;
}

/// A window's view under the release watch: the release counts wherever the focus went.
pub(crate) struct ReleaseWatch(pub(crate) AnyView);

impl Render for ReleaseWatch {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .capture_key_up(|event: &KeyUpEvent, _, cx| {
                if matches!(event.keystroke.key.as_str(), "enter" | "backspace" | "s") {
                    release(cx);
                }
            })
            .on_modifiers_changed(|event: &ModifiersChangedEvent, _, cx| {
                if !event.modifiers.secondary(cx) {
                    release(cx);
                }
            })
            .child(self.0.clone())
    }
}
