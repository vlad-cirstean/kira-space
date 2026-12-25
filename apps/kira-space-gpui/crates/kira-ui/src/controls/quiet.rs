//! Text that stands back: muted words, hints and toned notes.

use gpui::{Div, IntoElement, ParentElement as _, SharedString, Styled as _, div};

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

/// Muted words one step smaller: the meta beside a value.
pub fn muted_sm(body: impl Into<SharedString>) -> Div {
    muted(body).text_scale(TextSize::Sm)
}

/// [`muted`] around an element: an icon or a live value that stands back.
pub fn muted_box(child: impl IntoElement) -> Div {
    div().text_color(colours::FG_MUTED.hsla()).child(child)
}

/// [`toned`] around an element.
pub fn toned_box(tone: Tone, child: impl IntoElement) -> Div {
    div().text_color(tone.colour().hsla()).child(child)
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

/// Words in a status tone at the size around them.
pub fn toned(tone: Tone, body: impl Into<SharedString>) -> Div {
    div()
        .text_color(tone.colour().hsla())
        .child(text(body.into()))
}

/// A value that came from data, in the data font.
pub fn data_text(body: impl Into<SharedString>) -> Div {
    div().font_data().child(text(body.into()))
}
