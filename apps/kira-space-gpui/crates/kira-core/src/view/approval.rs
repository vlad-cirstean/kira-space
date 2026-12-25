//! The parts of an approval card that a kind's body draws with.

use gpui::{AnyElement, Div, IntoElement, ParentElement as _, SharedString, Styled as _, div, px};
use kira_ui::controls::{CardVariant, KeyValueColumns, KeyValueRow, card, key_value_row};
use kira_ui::row;
use kira_ui::scale::Space;
use kira_ui::style::KiraStyle as _;
use kira_ui::tokens::{Colour, colours, lengths};

use crate::approvals::Tone;

pub fn tone_colour(tone: Tone) -> Colour {
    match tone {
        Tone::Neutral => colours::FG_MUTED,
        Tone::Ok => colours::OK,
        Tone::Caution => colours::HUE_ORANGE,
        Tone::Warn => colours::WARN,
        Tone::Error => colours::ERROR,
    }
}

/// A label beside its value, as the details list them.
pub fn detail_row(label: String, value: impl IntoElement) -> KeyValueRow {
    key_value_row(KeyValueColumns::Approval, label, value)
}

/// The bordered box of one section of a body.
pub fn boxed(testid: impl Into<SharedString>, body: gpui::Div) -> AnyElement {
    card(CardVariant::Plain)
        .testid(testid)
        .data("approval-box", "")
        .child(body.flex().flex_col().min_w_0().gap(px(lengths::S_4)))
        .into_any_element()
}

/// A name and its value on one line, both in the data font: a parameter, a header, a variable.
pub fn data_pair(name: impl IntoElement, value: impl IntoElement) -> Div {
    row(Space::S2)
        .items_start()
        .font_data()
        .child(name)
        .child(div().min_w_0().child(value))
}
