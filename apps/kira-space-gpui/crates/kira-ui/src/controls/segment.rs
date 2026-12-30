//! One cell of a row of choices: the cells of `tabs`, the toggle rows and a toggle button.

use gpui::{Div, FontWeight, Stateful, Styled as _};

use super::press::{Face, FaceKind, Faced as _};
use crate::style::{KiraStyle as _, TextSize};
use crate::tokens::{Colour, colours};

/// The look the cells share: the chosen one takes its kind's fill and full ink, another rests in
/// `ink` and brightens under the pointer.
pub(crate) fn segment(
    el: Stateful<Div>,
    kind: FaceKind,
    selected: bool,
    disabled: bool,
    ink: Colour,
) -> Stateful<Div> {
    let ink = if selected { colours::FG } else { ink };
    el.radius_sm()
        .text_scale(TextSize::Md)
        .font_weight(FontWeight::MEDIUM)
        .text_color(ink.hsla())
        .face(
            Face::new(kind)
                .selected(selected)
                .disabled(disabled)
                .hover_ink(colours::FG.hsla()),
        )
}
