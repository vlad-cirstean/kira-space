//! The press seam of every clickable control: click, Enter and Space, one handler.

use std::rc::Rc;

use gpui::{
    App, ClickEvent, Div, ElementId, FocusHandle, InteractiveElement as _, KeyDownEvent,
    SharedString, Stateful, StatefulInteractiveElement as _, Window, div,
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
    // GPUI also clicks on the key's release; the key press below is the one that counts.
    el.on_click(move |event, window, cx| {
        if !matches!(event, ClickEvent::Keyboard(_)) {
            on_click(window, cx);
        }
    })
    .on_key_down(move |event: &KeyDownEvent, window, cx| {
        if matches!(event.keystroke.key.as_str(), "enter" | "space") {
            cx.stop_propagation();
            press(window, cx);
        }
    })
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use gpui::{
        Context, FocusHandle, IntoElement, KeyUpEvent, Keystroke, Render, TestAppContext, Window,
    };

    use super::pressable;

    struct Host(FocusHandle, Rc<Cell<u32>>);

    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let count = self.1.clone();
            let press =
                Rc::new(move |_: &mut Window, _: &mut gpui::App| count.set(count.get() + 1));
            pressable("button", &self.0, false, Some(press))
        }
    }

    /// GPUI clicks a focused element on the release of Enter and Space, after the press ran.
    #[gpui::test]
    fn a_key_press_and_release_runs_the_press_once(cx: &mut TestAppContext) {
        let count = Rc::new(Cell::new(0));
        let focus = cx.update(|cx| cx.focus_handle());
        let (handle, seen) = (focus.clone(), count.clone());
        let (_, cx) = cx.add_window_view(move |_, _| Host(handle, seen));
        cx.update(|window, cx| window.focus(&focus, cx));
        cx.run_until_parked();
        for key in ["enter", "space"] {
            cx.simulate_keystrokes(key);
            cx.simulate_event(KeyUpEvent {
                keystroke: Keystroke::parse(key).unwrap(),
            });
        }
        assert_eq!(count.get(), 2);
    }
}
