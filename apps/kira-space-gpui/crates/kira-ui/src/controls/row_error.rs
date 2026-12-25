//! The failure a row states: a button where the whole text is behind it, else the words.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    App, Div, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _, Point,
    RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled as _, Window, canvas,
    div,
};

use super::{MenuAt, Press, clipped, focus_for, pressable};
use crate::icon::icon;
use crate::mark::{mark, text};
use crate::scale::{IconSize, Space};
use crate::style::{FocusRing as _, KiraStyle as _, TextSize};
use crate::tokens::colours;

/// The key context of a control inside a row that answers Enter itself. A host that binds Enter to
/// opening the row lets the key through under it.
pub const ROW_CONTROL: &str = "KiraRowControl";

#[derive(IntoElement)]
pub struct ErrorChip {
    testid: SharedString,
    key: SharedString,
    label: SharedString,
    message: SharedString,
    open: MenuAt,
}

/// The error at the end of a row, cut to fit. A click, Enter or Space calls `open` with the point
/// under the chip; the press stays off the row. `label` is its accessible name.
pub fn error_chip(
    testid: impl Into<SharedString>,
    key: impl Into<SharedString>,
    label: impl Into<SharedString>,
    message: impl Into<SharedString>,
    open: impl Fn(Point<gpui::Pixels>, &mut Window, &mut App) + 'static,
) -> ErrorChip {
    ErrorChip {
        testid: testid.into(),
        key: key.into(),
        label: label.into(),
        message: message.into(),
        open: Rc::new(open),
    }
}

impl RenderOnce for ErrorChip {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let focus = focus_for(&self.key, window, cx);
        let under = Rc::new(Cell::new(Point::default()));
        let (drawn, open) = (under.clone(), self.open);
        let press: Press = Rc::new(move |window, cx| open(under.get(), window, cx));
        let chip = pressable(self.key, &focus, false, Some(press))
            .key_context(ROW_CONTROL)
            .role(Role::Button)
            .aria_label(self.label)
            .relative()
            .flex()
            .items_center()
            .gap_by(Space::S1)
            .ml_auto()
            .min_w_0()
            .focus_ring()
            .text_color(colours::ERROR.hsla())
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                canvas(
                    move |bounds, _, _| drawn.set(bounds.bottom_left()),
                    |_, (), _, _| {},
                )
                .absolute()
                .size_full(),
            )
            .child(icon("error").sized(IconSize::Sm))
            .child(clipped(self.message));
        mark(self.testid, chip).focus(&focus)
    }
}

/// The error at the end of a row that has nothing behind it.
pub fn row_error(message: impl Into<SharedString>) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .truncate()
        .text_right()
        .text_color(colours::ERROR.hsla())
        .child(text(message.into()))
}

/// The whole text of an error, wrapped, in the data font.
pub fn full_error(message: impl Into<SharedString>) -> Div {
    div()
        .font_data()
        .text_scale(TextSize::Md)
        .pad(Space::S2)
        .text_color(colours::ERROR.hsla())
        .child(text(message.into()))
}
