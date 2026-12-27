//! A popover opened at a point of the window, as the context menu is. Placement flips and clamps
//! to the window (`anchored`); a backdrop closes it on an outside click and Escape closes it when
//! it is the top layer.
//!
//! `gpui-component`'s `Popover` anchors to a trigger element, not to a point, so a popover opened
//! by a right click or a cell has no trigger to give it.

use gpui::prelude::FluentBuilder as _;
use gpui::{
    Anchor, AnyElement, App, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _,
    Pixels, Point, RenderOnce, SharedString, Styled as _, Window, anchored, deferred, div, px,
};

use crate::mark::mark;
use crate::overlay::Callback;
use crate::overlay::chrome::open_focus;
use crate::overlay::parts::plain_key;
use crate::overlay::surface::Surface as _;
use crate::scale::SURFACE_PAD;
use crate::setters::setters;
use crate::style::KiraStyle as _;
use crate::style::TextSize;
use crate::tokens::{lengths, numbers};

const WIDTH: f32 = 288.0;
const GAP: f32 = 4.0;

#[derive(IntoElement)]
pub struct PointPopover {
    testid: SharedString,
    at: Point<Pixels>,
    width: f32,
    flush: bool,
    body_focus: bool,
    top: bool,
    align_end: bool,
    inline: bool,
    under_toggle: bool,
    children: Vec<AnyElement>,
    on_close: Option<Callback>,
}

pub fn point_popover(testid: impl Into<SharedString>, at: Point<Pixels>) -> PointPopover {
    PointPopover {
        testid: testid.into(),
        at,
        width: WIDTH,
        flush: false,
        body_focus: false,
        top: true,
        align_end: false,
        inline: false,
        under_toggle: false,
        children: Vec::new(),
        on_close: None,
    }
}

setters!(PointPopover {
    /// A list popover with its own header, scroll list and footer rows: no padding or gap.
    flush: val(bool),
    width: val(f32),
    /// The body takes the keyboard itself, not the surface.
    body_focus: val(bool),
    top: val(bool),
    /// `at` is the surface's top right corner, not its top left one.
    align_end: val(bool),
    /// Draws the surface where it stands: the gallery.
    inline: val(bool),
    /// A button under the backdrop toggles this popover: the press that closes it stops there,
    /// or the click would open it again.
    under_toggle: val(bool),
    on_close: cb,
});

impl PointPopover {
    #[must_use]
    pub fn child(mut self, child: impl IntoElement) -> Self {
        self.children.push(child.into_any_element());
        self
    }
}

impl RenderOnce for PointPopover {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let focus = open_focus(&self.testid, !self.inline && !self.body_focus, window, cx);
        let (top, on_key, on_back) = (self.top, self.on_close.clone(), self.on_close);
        let surface = div()
            .id(SharedString::from(format!("{}:surface", self.testid)))
            .track_focus(&focus)
            .flex()
            .flex_col()
            .w(px(self.width))
            .max_w_full()
            .floating_surface()
            .text_scale(TextSize::Md)
            .when_flush(self.flush)
            .occlude()
            .on_key_down(move |event, window, cx| {
                if top
                    && plain_key(event) == Some("escape")
                    && let Some(close) = &on_key
                {
                    cx.stop_propagation();
                    close(window, cx);
                }
            })
            .children(self.children);
        let marked = mark(self.testid, surface).focus(&focus);
        if self.inline {
            return marked.into_any_element();
        }
        deferred(
            div()
                .id("popover-backdrop")
                .absolute()
                .inset_0()
                .when(self.under_toggle, gpui::InteractiveElement::occlude)
                .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                    if let Some(close) = &on_back {
                        close(window, cx);
                    }
                })
                .child(
                    anchored()
                        .anchor(if self.align_end {
                            Anchor::TopRight
                        } else {
                            Anchor::TopLeft
                        })
                        .position(self.at)
                        .offset(gpui::point(px(0.0), px(GAP)))
                        .snap_to_window_with_margin(px(lengths::S_1))
                        .child(marked),
                ),
        )
        .priority(numbers::Z_POPOVER as usize)
        .into_any_element()
    }
}

trait Flush: gpui::Styled + Sized {
    fn when_flush(self, flush: bool) -> Self {
        if flush {
            self.overflow_hidden()
        } else {
            self.p(px(SURFACE_PAD)).gap(px(SURFACE_PAD))
        }
    }
}

impl<T: gpui::Styled + Sized> Flush for T {}
