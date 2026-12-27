//! The two overlay surfaces and the scrim, from the tokens: `floatingSurface` (popover, menu,
//! toast) and `dialogSurface` (dialog, palette, prompt) of the web theme.

use gpui::{
    Anchored, App, Div, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _,
    Point, Styled, Window, anchored, deferred, div, px,
};

use crate::layout::row;
use crate::scale::{SHEET_SHARE, Space, Width};
use crate::style::KiraStyle as _;
use crate::tokens::{colours, lengths, numbers};

/// `layer` sized to the window and drawn from its origin, however small the box of the view that
/// hosts it. Goes under `deferred`.
pub(crate) fn over_window<E: Styled + IntoElement>(layer: E, window: &Window) -> Anchored {
    let viewport = window.viewport_size();
    anchored()
        .position(Point::default())
        .child(layer.w(viewport.width).h(viewport.height))
}

/// The buttons whose press outside a popover or menu closes it.
pub(crate) fn dismisses(button: MouseButton) -> bool {
    matches!(
        button,
        MouseButton::Left | MouseButton::Right | MouseButton::Middle
    )
}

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

/// A pane lying over the right of the `relative` box it is a child of, the rest dimmed; a press on
/// the dimmed part closes it. `width` is at most this, and nine tenths of the box's.
pub fn side_sheet(
    width: f32,
    within: f32,
    pane: impl IntoElement,
    close: impl Fn(&mut Window, &mut App) + 'static,
) -> Div {
    let pane = div()
        .h_full()
        .flex_none()
        .w(px(width.min(within * SHEET_SHARE)))
        .rule_left()
        .edge()
        .bg(colours::BG.hsla())
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(pane);
    div()
        .absolute()
        .inset_0()
        .flex()
        .justify_end()
        .scrim()
        .occlude()
        .on_mouse_down(MouseButton::Left, move |_, window, cx| close(window, cx))
        .child(pane)
}

/// A floating box of words and its actions, such as a standing notice.
pub fn floating_card() -> Div {
    row(Space::S5).pad(Space::S5).floating_surface()
}
