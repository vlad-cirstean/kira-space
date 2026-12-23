//! The chord chip.

use gpui::{IntoElement, ParentElement as _, SharedString, Styled as _, div, px};

use crate::mark::{mark, text};
use crate::style::{KiraStyle as _, TextSize};
use crate::tokens::{colours, lengths};

/// A key or chord chip: `kbd`.
pub fn kbd(chord: impl Into<SharedString>) -> impl IntoElement {
    let chord = chord.into();
    mark(
        "kbd",
        div()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .h(px(lengths::H_XS - 2.0))
            .min_w(px(lengths::H_XS - 2.0))
            .px(px(lengths::S_2))
            .radius_sm()
            .bg(colours::BG_INPUT.hsla())
            .text_color(colours::FG_MUTED.hsla())
            .text_scale(TextSize::Sm)
            .child(text(chord.clone())),
    )
    .data("shortcut", chord)
}
