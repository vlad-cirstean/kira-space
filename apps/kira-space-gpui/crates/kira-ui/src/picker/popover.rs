//! The popup around a picker body: gpui-component's popover with a button trigger, opened and
//! closed by the trigger, by Escape on an empty search and by a pick.

use std::rc::Rc;

use gpui::{
    AnyElement, App, IntoElement, ParentElement as _, RenderOnce, SharedString, Styled as _,
    Window, div, px,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::popover::Popover;

use crate::mark::{mark, text};
use crate::tokens::lengths;

type Body = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>;

/// A button that opens `body` under it.
#[derive(IntoElement)]
pub struct PickerPopover {
    testid: SharedString,
    label: SharedString,
    body: Body,
    width: f32,
}

pub fn picker_popover(
    testid: impl Into<SharedString>,
    label: impl Into<SharedString>,
    body: impl Fn(&mut Window, &mut App) -> AnyElement + 'static,
) -> PickerPopover {
    PickerPopover {
        testid: testid.into(),
        label: label.into(),
        body: Rc::new(body),
        width: 320.0,
    }
}

impl PickerPopover {
    #[must_use]
    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }
}

impl RenderOnce for PickerPopover {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let body = self.body;
        let width = self.width;
        let trigger = Button::new(SharedString::from(format!("{}-button", self.testid)))
            .ghost()
            .child(text(self.label));
        mark(
            self.testid.clone(),
            Popover::new(SharedString::from(format!("{}-popover", self.testid)))
                .trigger(trigger)
                .content(move |_, window, cx| {
                    div()
                        .w(px(width))
                        .h(px(lengths::ROW_HEIGHT * 10.0))
                        .child(body(window, cx))
                }),
        )
        .data("haspopup", "listbox")
    }
}
