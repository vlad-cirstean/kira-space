//! The window the layer tests focus in. `kira-core` compiles this file into its own layer tests, so
//! there is one copy and no feature that only a test turns on.

use gpui::{
    Context, FocusHandle, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    TestAppContext, VisualTestContext, Window, div,
};

struct Drawn([FocusHandle; 3]);

impl Render for Drawn {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().children(self.0.iter().map(|handle| div().track_focus(handle)))
    }
}

/// A drawn window with three focusable elements, and their handles.
pub(super) fn focus_window(cx: &mut TestAppContext) -> (VisualTestContext, [FocusHandle; 3]) {
    let handles: [FocusHandle; 3] = cx.update(|cx| std::array::from_fn(|_| cx.focus_handle()));
    let drawn = handles.clone();
    let window = cx.add_window(|_, _| Drawn(drawn));
    cx.run_until_parked();
    (VisualTestContext::from_window(window.into(), cx), handles)
}
