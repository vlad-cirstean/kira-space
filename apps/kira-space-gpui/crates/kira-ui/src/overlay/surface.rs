//! The two overlay surfaces and the scrim, from the tokens: `floatingSurface` (popover, menu,
//! toast) and `dialogSurface` (dialog, palette, prompt) of the web theme.

use std::rc::Rc;

use gpui::{
    AnyElement, App, Div, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce,
    SharedString, Styled, Window, div, px,
};

use crate::layout::row;
use crate::overlay::Callback;
use crate::overlay::float::{Hosting, Layer, Outside};
use crate::overlay::list_panel::{ListPanel, list_panel};
use crate::overlay::parts::plain_key;
use crate::scale::{SHEET_SHARE, Space, Width};
use crate::style::KiraStyle as _;
use crate::tokens::{colours, lengths};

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

/// A floating panel hung under the `relative` box it is a child of, over what follows it. Give it
/// `on_close` and it is a layer.
pub fn drop_panel(inset: Space, width: Width, panel: impl IntoElement) -> ListPanel {
    let surface = div().wide(width).floating_surface().occlude().child(panel);
    list_panel(surface).under(inset.px())
}

/// A pane lying over the right of the `relative` box it is a child of, the rest dimmed; a press on
/// the dimmed part or Escape closes it. `width` is at most this, and nine tenths of the box's.
pub fn side_sheet(
    width: f32,
    within: f32,
    pane: impl IntoElement,
    close: impl Fn(&mut Window, &mut App) + 'static,
) -> SideSheet {
    SideSheet {
        width: width.min(within * SHEET_SHARE),
        pane: pane.into_any_element(),
        close: Rc::new(close),
        inline: false,
    }
}

#[derive(IntoElement)]
pub struct SideSheet {
    width: f32,
    pane: AnyElement,
    close: Callback,
    inline: bool,
}

impl SideSheet {
    /// Stays out of the window's stack: the gallery.
    #[must_use]
    pub fn inline(mut self) -> Self {
        self.inline = true;
        self
    }
}

impl RenderOnce for SideSheet {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = SharedString::new_static("side-sheet");
        let hosting = if self.inline {
            Hosting::Bare
        } else {
            Hosting::Own
        };
        let layer = Layer::hold(&key, hosting, false, None, window, cx);
        let pane = div()
            .h_full()
            .flex_none()
            .w(px(self.width))
            .rule_left()
            .edge()
            .bg(colours::BG.hsla())
            .on_any_mouse_down(|_, _, cx| cx.stop_propagation())
            .child(self.pane);
        let (held, close) = (layer.clone(), self.close.clone());
        let scrim = div()
            .id("side-sheet-scrim")
            .absolute()
            .inset_0()
            .flex()
            .justify_end()
            .scrim()
            .occlude()
            .on_key_down(move |event, window, cx| {
                if plain_key(event) == Some("escape") && held.is_top(cx) {
                    cx.stop_propagation();
                    close(window, cx);
                }
            })
            .child(pane);
        layer.dismissed_on(scrim, Outside::default(), self.close)
    }
}

/// A floating box of words and its actions, such as a standing notice.
pub fn floating_card() -> Div {
    row(Space::S5).pad(Space::S5).floating_surface()
}
