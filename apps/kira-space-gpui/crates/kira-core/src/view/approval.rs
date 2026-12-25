//! The parts of an approval card that a kind's body draws with.

use gpui::{AnyElement, IntoElement, ParentElement as _, SharedString, Styled as _, div, px};
use kira_ui::mark::{mark, text};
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
pub fn detail_row(label: String, value: impl IntoElement) -> gpui::Div {
    div()
        .flex()
        .gap(px(lengths::S_5))
        .child(
            div()
                .w(px(96.0))
                .flex_none()
                .text_color(colours::FG_MUTED.hsla())
                .child(text(label)),
        )
        .child(div().min_w_0().flex_1().child(value))
}

/// The bordered box of one section of a body.
pub fn boxed(testid: impl Into<SharedString>, body: gpui::Div) -> AnyElement {
    let body = body
        .flex()
        .flex_col()
        .gap(px(lengths::S_4))
        .p(px(lengths::S_5))
        .min_w_0()
        .border_1()
        .border_color(colours::BORDER.hsla())
        .rounded(px(lengths::S_2));
    mark(testid, body)
        .data("approval-box", "")
        .into_any_element()
}
