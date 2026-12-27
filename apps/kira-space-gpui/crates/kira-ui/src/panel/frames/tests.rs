use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, TestAppContext,
    Window, div,
};
use gpui_component::input::InputState;

use super::{FindLabels, find_bar};

struct Host {
    input: Entity<InputState>,
    steps: Rc<Cell<i32>>,
}

impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let (next, previous) = (self.steps.clone(), self.steps.clone());
        div().child(
            find_bar(
                "find",
                &self.input,
                "1/2",
                FindLabels::new("p", "n", "c", "f", "x"),
            )
            .on_next(move |_, _| next.set(next.get() + 10))
            .on_previous(move |_, _| previous.set(previous.get() - 1)),
        )
    }
}

// The input binds Enter too: a host that also heard its event would step twice.
#[gpui::test]
fn enter_steps_once_each_way(cx: &mut TestAppContext) {
    cx.update(gpui_component::init);
    let steps = Rc::new(Cell::new(0));
    let held = steps.clone();
    let (host, cx) = cx.add_window_view(|window, cx| Host {
        input: cx.new(|cx| InputState::new(window, cx)),
        steps: held,
    });
    let input = host.read_with(cx, |host, _| host.input.clone());
    cx.update(|window, cx| input.update(cx, |input, cx| input.focus(window, cx)));
    cx.run_until_parked();
    cx.simulate_keystrokes("enter");
    assert_eq!(steps.get(), 10);
    cx.simulate_keystrokes("shift-enter");
    assert_eq!(steps.get(), 9);
}
