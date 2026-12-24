//! The chord chip.

use gpui::{IntoElement, ParentElement as _, SharedString, Styled as _, div, px};

use crate::mark::{mark, text};
use crate::style::{KiraStyle as _, TextSize};
use crate::tokens::{colours, lengths};

/// A chord as printed, with the registry id and the `aria-keyshortcuts` form when it runs one.
#[derive(Clone, Debug, Default)]
pub struct Chord {
    pub text: SharedString,
    pub id: Option<SharedString>,
    pub aria: Option<SharedString>,
}

impl<T: Into<SharedString>> From<T> for Chord {
    fn from(text: T) -> Self {
        Self {
            text: text.into(),
            ..Self::default()
        }
    }
}

impl Chord {
    pub(crate) fn key(&self) -> SharedString {
        self.id.clone().unwrap_or_else(|| self.text.clone())
    }
}

/// A key or chord chip: `kbd`.
pub fn kbd(chord: impl Into<Chord>) -> impl IntoElement {
    chip("kbd", chord.into())
}

/// The chip under `testid`: a control names its own `<testid>-shortcut`.
pub(super) fn chip(testid: impl Into<SharedString>, chord: Chord) -> impl IntoElement {
    let key = chord.key();
    mark(
        testid,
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
            .child(text(chord.text)),
    )
    .data("shortcut", key)
}
