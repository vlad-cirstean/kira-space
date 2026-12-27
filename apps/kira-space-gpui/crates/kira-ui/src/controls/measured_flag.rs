//! A flag a control measures from its drawn children and draws itself by.

use gpui::{App, Entity};

/// Keeps what prepaint measured and asks for the frame that draws it. Deferred, because gpui
/// drops a notify and a `Window::refresh` while a frame is drawn.
pub(super) fn keep_measured(flag: &Entity<bool>, now: bool, cx: &mut App) {
    if now != *flag.read(cx) {
        let flag = flag.clone();
        cx.defer(move |cx| {
            flag.update(cx, |flag, cx| {
                *flag = now;
                cx.notify();
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use gpui::{Context, IntoElement, Render, Styled as _, TestAppContext};
    use gpui::{Window, div, px};

    use crate::controls::clamped;

    struct Tall(Rc<Cell<usize>>);

    impl Render for Tall {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            self.0.set(self.0.get() + 1);
            clamped(
                "tall",
                "tall",
                20.,
                false,
                ("more".into(), "less".into()),
                div().w(px(10.)).h(px(200.)),
                |_, _| {},
            )
        }
    }

    /// Nothing else redraws an idle window, so the measurement has to ask for its own frame.
    #[gpui::test]
    fn a_measured_overflow_draws_again_by_itself(cx: &mut TestAppContext) {
        cx.update(gpui_component::init);
        let drawn = Rc::new(Cell::new(0));
        let (_, cx) = cx.add_window_view({
            let drawn = drawn.clone();
            |_, _| Tall(drawn)
        });
        cx.run_until_parked();
        assert!(drawn.get() >= 2, "drawn {} times", drawn.get());
    }
}
