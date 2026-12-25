//! Text that stands back: muted words, hints and toned notes.

use gpui::{Div, ParentElement as _, SharedString, Styled as _, div};

use super::tone::Tone;
use crate::mark::text;
use crate::style::{KiraStyle as _, TextSize};
use crate::tokens::colours;

/// Muted words at the size around them.
pub fn muted(body: impl Into<SharedString>) -> Div {
    div()
        .text_color(colours::FG_MUTED.hsla())
        .child(text(body.into()))
}

/// The small subtle line that explains what is above it.
pub fn hint(body: impl Into<SharedString>) -> Div {
    note(Tone::Muted, body)
}

/// A small line in a status tone.
pub fn note(tone: Tone, body: impl Into<SharedString>) -> Div {
    div()
        .text_scale(TextSize::Sm)
        .text_color(tone.colour().hsla())
        .child(text(body.into()))
}
