//! One physical press of a submit or answer chord is taken once, app wide: what takes the answered
//! surface's place must not take the same press.

use gpui::{
    AnyView, App, Context, Global, InteractiveElement as _, IntoElement, KeyUpEvent,
    ModifiersChangedEvent, ParentElement as _, Render, Styled as _, Subscription, Window, div,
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
    match key_repeat() {
        Some(repeat) => !repeat,
        None => !std::mem::replace(&mut cx.default_global::<Latch>().spent, true),
    }
}

/// Whether the key press being handled is a repeat, where the platform can say.
#[cfg(target_os = "macos")]
fn key_repeat() -> Option<bool> {
    use objc2_app_kit::{NSApplication, NSEventType};
    let app = NSApplication::sharedApplication(objc2::MainThreadMarker::new()?);
    let event = app.currentEvent()?;
    (event.r#type() == NSEventType::KeyDown).then(|| event.isARepeat())
}

#[cfg(not(target_os = "macos"))]
fn key_repeat() -> Option<bool> {
    None
}

fn release(cx: &mut App) {
    cx.default_global::<Latch>().spent = false;
}

/// A window's view under the release watch: the release counts wherever the focus went. A change of
/// activation counts as one, as the other app takes the real release.
pub(crate) struct ReleaseWatch {
    view: AnyView,
    _activation: Subscription,
}

impl ReleaseWatch {
    pub(crate) fn new(view: AnyView, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let _activation = cx.observe_window_activation(window, |_, _, cx| release(cx));
        Self { view, _activation }
    }
}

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
            .child(self.view.clone())
    }
}
