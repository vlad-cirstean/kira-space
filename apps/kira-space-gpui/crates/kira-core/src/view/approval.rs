//! The parts of an approval card that a kind's body draws with.

use gpui::{AnyElement, IntoElement, SharedString};
use kira_ui::controls::{CardVariant, KeyValueColumns, card, key_value_row};
use kira_ui::tokens::{Colour, colours};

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
pub fn detail_row(label: String, value: impl IntoElement) -> gpui::Div {
    key_value_row(KeyValueColumns::Approval, label, value)
}

/// The bordered box of one section of a body.
pub fn boxed(testid: impl Into<SharedString>, body: gpui::Div) -> AnyElement {
    card(CardVariant::Plain)
        .base(body)
        .testid(testid)
        .data("approval-box", "")
        .into_any_element()
}
