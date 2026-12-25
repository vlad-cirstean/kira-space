//! Text that stands back: muted words, hints and toned notes.

use gpui::{Div, IntoElement, ParentElement as _, SharedString, Styled as _, div};

use super::tone::Tone;
use crate::icon::icon;
use crate::mark::text;
use crate::scale::IconSize;
use crate::style::{KiraStyle as _, TextSize};
use crate::tokens::{Colour, colours};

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

/// [`muted`] around an element that draws its own words, such as a live time.
pub fn muted_of(body: impl IntoElement) -> Div {
    div().text_color(colours::FG_MUTED.hsla()).child(body)
}

/// [`toned`] around such an element.
pub fn toned_of(tone: Tone, body: impl IntoElement) -> Div {
    div().text_color(tone.colour().hsla()).child(body)
}

/// The small subtle line that explains what is above it.
pub fn hint(body: impl Into<SharedString>) -> Div {
    note(Tone::Muted, body)
}

/// [`hint`]'s look around words that draw their own marks, such as ranges in the data font.
pub fn hint_of(body: impl IntoElement) -> Div {
    div()
        .text_scale(TextSize::Sm)
        .text_color(colours::FG_SUBTLE.hsla())
        .child(body)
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

/// Words at a step of the text scale, in the colour around them.
pub fn sized(size: TextSize, body: impl Into<SharedString>) -> Div {
    div().text_scale(size).child(text(body.into()))
}

/// A small icon in a status tone, such as the mark of a broken row.
pub fn toned_icon(tone: Tone, name: impl Into<SharedString>, size: IconSize) -> Div {
    div()
        .text_color(tone.colour().hsla())
        .child(icon(name).sized(size))
}

/// A value that came from data, in the data font.
pub fn data_text(body: impl Into<SharedString>) -> Div {
    div().font_data().child(text(body.into()))
}

/// Words in a colour that states no status: syntax, request method, the data's own.
pub fn inked(colour: Colour, body: impl Into<SharedString>) -> Div {
    div().text_color(colour.hsla()).child(text(body.into()))
}

/// [`inked`] in medium weight: a figure that leads its row.
pub fn inked_medium(colour: Colour, body: impl Into<SharedString>) -> Div {
    inked(colour, body).medium()
}

/// [`inked`] in semibold weight: the word a command or request turns on.
pub fn inked_semibold(colour: Colour, body: impl Into<SharedString>) -> Div {
    inked(colour, body).semibold()
}

/// Text that came from data and draws its own marks: a box in the data font around it.
pub fn data_of(body: impl IntoElement) -> Div {
    div().min_w_0().font_data().child(body)
}
