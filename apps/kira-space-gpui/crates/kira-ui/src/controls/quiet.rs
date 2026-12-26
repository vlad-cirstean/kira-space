//! Text that stands back: muted words, hints and toned notes.

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, Div, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce,
    SharedString, Styled as _, Window, div, relative,
};

use super::measured_flag::keep_measured;
use super::tone::Tone;
use crate::icon::icon;
use crate::layout::row;
use crate::mark::{Text, text};
use crate::overlay::{DelayedTooltip as _, tooltip_card, tooltip_of};
use crate::scale::{IconSize, SNUG_LINE, Space};
use crate::style::{KiraStyle as _, TextSize, Truncate, one_line};
use crate::tokens::{Colour, colours};

/// Muted words at the size around them.
pub fn muted(body: impl Into<SharedString>) -> Div {
    muted_of(text(body.into()))
}

/// A sentence with its first `word`, a command or name, in the data font.
pub fn text_with_data(body: impl Into<SharedString>, word: &str) -> Text {
    let body = body.into();
    let at = body.find(word);
    text(body).data_ranges(at.map(|at| at..at + word.len()))
}

/// The muted name over a value or a choice that is no field.
pub fn muted_label(body: impl Into<SharedString>) -> Div {
    muted(body).medium().line_height(TextSize::Md.size())
}

/// [`muted_label`] with a subtle aside after it.
pub fn muted_label_noted(label: impl Into<SharedString>, note: impl Into<SharedString>) -> Div {
    div()
        .flex()
        .flex_wrap()
        .gap(Space::S4.px())
        .line_height(TextSize::Md.size())
        .child(muted_label(label))
        .child(subtle(note))
}

/// A file's path in a footer: one small subtle line of data text, cut at the end.
pub fn path_line(body: impl Into<SharedString>) -> impl IntoElement {
    clipped_inked(colours::FG_SUBTLE, body)
        .min_w_0()
        .font_data()
        .text_scale(TextSize::Sm)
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

/// A failure written as words in a row, a cell or a log, where the web draws no alert box. A
/// form's error is `field_error`, a failed step's `error_alert`.
pub fn failure_words(body: impl Into<SharedString>) -> Div {
    toned(Tone::Error, body)
}

/// [`failure_words`] around an element that draws its own words.
pub fn failure_words_of(body: impl IntoElement) -> Div {
    toned_of(Tone::Error, body)
}

/// Muted words one step smaller: the meta beside a value.
pub fn muted_sm(body: impl Into<SharedString>) -> Div {
    muted(body).text_scale(TextSize::Sm)
}

/// [`muted`] two steps smaller around an element that draws its own words, such as an age that
/// ticks.
pub fn muted_xs_of(body: impl IntoElement) -> Div {
    muted_of(body).text_scale(TextSize::Xs)
}

/// Muted words one step smaller around an element that draws them, such as a row of pieces.
pub fn muted_sm_of(body: impl IntoElement) -> Div {
    muted_of(body).text_scale(TextSize::Sm)
}

/// The small subtle line that explains what is above it.
pub fn hint(body: impl Into<SharedString>) -> Div {
    note(Tone::Muted, body)
}

/// [`hint`]'s look around words that draw their own marks, such as ranges in the data font.
pub fn hint_of(body: impl IntoElement) -> Div {
    note_of(Tone::Muted, body)
}

/// [`note`]'s look around an element that draws its own words.
pub fn note_of(tone: Tone, body: impl IntoElement) -> Div {
    div()
        .text_scale(TextSize::Sm)
        .text_color(tone.colour().hsla())
        .child(body)
}

/// Muted colour around an element that draws itself, such as an icon.
pub fn muted_of(body: impl IntoElement) -> Div {
    div().text_color(colours::FG_MUTED.hsla()).child(body)
}

/// A status tone around an element that draws its own words.
pub fn toned_of(tone: Tone, body: impl IntoElement) -> Div {
    div().text_color(tone.colour().hsla()).child(body)
}

/// [`inked`] around an element that draws itself.
pub fn inked_of(colour: Colour, body: impl IntoElement) -> Div {
    div().text_color(colour.hsla()).child(body)
}

/// A step of the text scale around an element that draws its own words.
pub fn sized_of(size: TextSize, body: impl IntoElement) -> Div {
    div().text_scale(size).child(body)
}

/// Medium weight around an element that draws its own words.
pub fn medium_of(body: impl IntoElement) -> Div {
    div().medium().child(body)
}

/// The UI font around a control inside a data cell.
pub fn ui_of(body: impl IntoElement) -> Div {
    div().font_ui().child(body)
}

/// Italic words in a status tone: a remark about what follows.
pub fn remark(tone: Tone, body: impl Into<SharedString>) -> Div {
    toned(tone, body).italic()
}

/// Muted words set off by a rule at their left: an answer under what it answers.
pub fn quoted(body: impl Into<SharedString>) -> Div {
    muted(body)
        .border_l(Space::S1.px())
        .border_color(colours::BORDER.hsla())
        .pl(Space::S4.px())
}

/// The one letter a changed file's state is named by, in the data font.
pub fn status_letter(letter: impl Into<SharedString>, colour: Colour) -> Div {
    div()
        .font_data()
        .text_scale(TextSize::Sm)
        .line_height(relative(1.0))
        .text_color(colour.hsla())
        .child(text(letter.into()))
}

/// A field's help text: a hint on the web's tighter leading.
pub fn field_help(body: impl Into<SharedString>) -> Div {
    hint(body).line_height(relative(SNUG_LINE))
}

/// A small line in a status tone.
pub fn note(tone: Tone, body: impl Into<SharedString>) -> Div {
    note_of(tone, text(body.into()))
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

/// One line of text, cut with an ellipsis where its box ends.
pub fn clipped(body: impl Into<SharedString>) -> Div {
    div()
        .truncated(Truncate::End)
        .child(text(single_line(body.into())))
}

/// [`clipped`] that offers its whole text on hover, only while cut: the web's `TruncatedText`.
pub fn clipped_tip(id: impl Into<SharedString>, body: impl Into<SharedString>) -> ClippedTip {
    ClippedTip {
        id: id.into(),
        body: single_line(body.into()),
        drawn: None,
    }
}

#[derive(IntoElement)]
pub struct ClippedTip {
    id: SharedString,
    body: SharedString,
    drawn: Option<Text>,
}

impl ClippedTip {
    /// Draws `words`, one line with its own highlights and marks, in place of the plain text. The
    /// card still shows the plain `body`.
    #[must_use]
    pub fn drawn(mut self, words: Text) -> Self {
        self.drawn = Some(words);
        self
    }
}

impl RenderOnce for ClippedTip {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let id = ElementId::Name(self.id);
        let cut = window.use_keyed_state(id.clone(), cx, |_, _| false);
        let shown = *cut.read(cx);
        let tip = tooltip_of(tooltip_card(self.body.clone()));
        let whole = match &self.drawn {
            Some(words) => words.styled().into_any_element(),
            None => self.body.clone().into_any_element(),
        };
        let seen = match self.drawn {
            Some(words) => div().truncated(Truncate::End).child(words),
            None => clipped(self.body),
        };
        div()
            .relative()
            .min_w_0()
            // The second child is never painted: it lays the text out unconstrained.
            .on_children_prepainted(move |bounds, _, cx| {
                let now =
                    matches!(&bounds[..], [seen, whole] if whole.size.width > seen.size.width);
                keep_measured(&cut, now, cx);
            })
            .child(seen)
            .child(
                div()
                    .absolute()
                    .invisible()
                    .whitespace_nowrap()
                    .child(whole),
            )
            .id(id)
            .when(shown, |el| el.delayed_tooltip(tip))
    }
}

/// One line that the box around it clips, such as a cell that cuts at its own edge.
pub fn unbroken(body: impl Into<SharedString>) -> Div {
    div()
        .whitespace_nowrap()
        .child(text(single_line(body.into())))
}

/// One line cut at its box's edge with no ellipsis: the web's `truncate` on a flex box, whose text
/// overflows as an anonymous item.
pub fn cut(body: impl Into<SharedString>) -> Div {
    unbroken(body).overflow_hidden()
}

/// [`clipped`] in a colour of its own.
pub fn clipped_inked(colour: Colour, body: impl Into<SharedString>) -> Div {
    clipped(body).text_color(colour.hsla())
}

/// An icon and its words in one colour, the words cut where the line ends.
pub fn glyph_line(
    name: impl Into<SharedString>,
    words: impl Into<SharedString>,
    colour: Colour,
) -> Div {
    row(Space::S2)
        .min_w_0()
        .text_color(colour.hsla())
        .child(icon(name).sized(IconSize::Sm))
        .child(clipped(words))
}

/// [`clipped`] in medium weight: the title that leads its row.
pub fn clipped_medium(body: impl Into<SharedString>) -> Div {
    clipped(body).medium()
}

/// A small [`glyph_line`] around words that draw their own marks, its icon one step down.
pub fn glyph_line_sm(
    name: impl Into<SharedString>,
    words: impl IntoElement,
    colour: Colour,
) -> Div {
    div()
        .text_scale(TextSize::Sm)
        .text_color(colour.hsla())
        .truncated(Truncate::End)
        .child(
            row(Space::S1)
                .child(icon(name).sized(IconSize::Xs))
                .child(words),
        )
}

/// A line break would draw a second line even in a box that does not wrap.
pub(super) fn single_line(body: SharedString) -> SharedString {
    if body.contains('\n') {
        one_line(&body).into()
    } else {
        body
    }
}
