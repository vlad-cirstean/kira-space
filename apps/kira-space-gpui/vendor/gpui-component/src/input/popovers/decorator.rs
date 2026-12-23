use std::rc::Rc;

use gpui::{AnyElement, App, Global, SharedString};

/// A part of an input popover the crate draws itself.
pub enum PopoverPart {
    CompletionMenu,
    CompletionRow {
        label: SharedString,
        detail: Option<SharedString>,
        selected: bool,
    },
    Hover {
        text: SharedString,
    },
}

type Decorator = Rc<dyn Fn(PopoverPart, AnyElement) -> AnyElement>;

struct PopoverDecorator(Decorator);

impl Global for PopoverDecorator {}

/// Lets the app wrap each popover part, for example to give it a test mark.
pub fn set_popover_decorator(
    cx: &mut App,
    decorator: Rc<dyn Fn(PopoverPart, AnyElement) -> AnyElement>,
) {
    cx.set_global(PopoverDecorator(decorator));
}

pub(crate) fn decorate(
    part: impl FnOnce() -> PopoverPart,
    element: AnyElement,
    cx: &App,
) -> AnyElement {
    match cx.try_global::<PopoverDecorator>() {
        Some(held) => (held.0)(part(), element),
        None => element,
    }
}
