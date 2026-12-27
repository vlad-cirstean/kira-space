use std::rc::Rc;

use gpui::{AppContext as _, TestAppContext};
use gpui_component::input::InputState;

use super::{Offer, Offers, SuggestField, SuggestSource};

/// Lists its one word only when asked for everything.
struct OnDemand;

impl SuggestSource for OnDemand {
    fn offers(&self, _: &str, caret: usize, all: bool, _: &mut gpui::App) -> Option<Offers> {
        all.then(|| Offers {
            from: caret,
            to: caret,
            offers: vec![Offer::new("host")],
        })
    }
}

#[gpui::test]
fn the_suggest_key_lists_and_prose_still_wraps_a_selection(cx: &mut TestAppContext) {
    cx.update(gpui_component::init);
    let (field, cx) = cx.add_window_view(|window, cx| {
        let input = cx.new(|cx| InputState::new(window, cx));
        SuggestField::new("field", &input, Rc::new(OnDemand), window, cx).auto_close(false)
    });
    let input = field.read_with(cx, |field, _| field.input().clone());
    let read = |cx: &mut gpui::VisualTestContext| input.read_with(cx, |i, _| i.value().to_string());
    cx.update(|window, cx| input.update(cx, |i, cx| i.focus(window, cx)));
    cx.run_until_parked();

    cx.simulate_keystrokes("ctrl-space tab");
    assert_eq!(read(cx), "host");

    // No pairing at a bare caret, wrapping over a selection.
    cx.simulate_input("(");
    assert_eq!(read(cx), "host(");
    input.update(cx, |i, cx| i.set_selected_range(0..4, cx));
    cx.simulate_input("\"");
    assert_eq!(read(cx), "\"host\"(");
}
