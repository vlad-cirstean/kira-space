//! The two overlay surfaces and the scrim, from the tokens: `floatingSurface` (popover, menu,
//! toast) and `dialogSurface` (dialog, palette, prompt) of the web theme.

use gpui::{
    Div, InteractiveElement as _, IntoElement, ParentElement as _, Styled, deferred, div, px,
};

use crate::layout::row;
use crate::scale::{Space, Width};
use crate::style::KiraStyle as _;
use crate::tokens::{colours, lengths, numbers};

pub trait Surface: Styled + Sized {
    /// Popover, menu and toast.
    fn floating_surface(self) -> Self {
        self.radius()
            .framed()
            .edge()
            .bg(colours::BG_ELEVATED.hsla())
            .text_color(colours::FG.hsla())
            .shadow_md()
    }

    /// Dialog, command palette and text prompt.
    fn dialog_surface(self) -> Self {
        self.radius()
            .framed()
            .edge()
            .bg(colours::BG_DIALOG.hsla())
            .text_color(colours::FG.hsla())
            .shadow_md()
    }

    /// The dimmed layer behind a modal.
    fn scrim(self) -> Self {
        self.bg(colours::SCRIM.hsla())
    }

    /// One row of a menu, palette or suggestion list.
    fn list_row(self) -> Self {
        self.h(px(lengths::CONTROL_H))
            .px(px(lengths::S_2))
            .gap(px(lengths::S_2))
            .radius_sm()
    }
}

impl<T: Styled + Sized> Surface for T {}

/// A floating panel hung under the `relative` box it is a child of, over what follows it.
pub fn drop_panel(inset: Space, width: Width, panel: impl IntoElement) -> Div {
    let surface = div().wide(width).floating_surface().occlude().child(panel);
    div()
        .absolute()
        .top_full()
        .left(inset.px())
        .child(deferred(surface).with_priority(numbers::Z_POPOVER as usize))
}

/// A floating box of words and its actions, such as a standing notice.
pub fn floating_card() -> Div {
    row(Space::S5).pad(Space::S5).floating_surface()
}
