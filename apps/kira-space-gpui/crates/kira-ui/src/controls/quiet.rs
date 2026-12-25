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

/// Subtle words at the size around them.
pub fn subtle(body: impl Into<SharedString>) -> Div {
    toned(Tone::Muted, body)
}

/// Words in a status tone at the size around them.
pub fn toned(tone: Tone, body: impl Into<SharedString>) -> Div {
    div()
        .text_color(tone.colour().hsla())
        .child(text(body.into()))
}

/// Muted words one step smaller: the meta beside a value.
pub fn muted_sm(body: impl Into<SharedString>) -> Div {
    muted(body).text_scale(TextSize::Sm)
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

/// A value that came from data, in the data font.
pub fn data_text(body: impl Into<SharedString>) -> Div {
    div().font_data().child(text(body.into()))
}
