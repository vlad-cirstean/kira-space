//! A popover opened at a point of the window, as the context menu is. Placement flips and clamps
//! to the window (`anchored`); a backdrop closes it on an outside click and Escape closes it when
//! it is the top layer.
//!
//! `gpui-component`'s `Popover` anchors to a trigger element, not to a point, so a popover opened
//! by a right click or a cell has no trigger to give it.

use gpui::{
    AnyElement, App, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _, Pixels,
    Point, RenderOnce, SharedString, Styled as _, Window, anchored, deferred, div, px,
};

use crate::controls::focus_for;
use crate::mark::mark;
use crate::overlay::Callback;
use crate::overlay::parts::plain_key;
use crate::overlay::surface::Surface as _;
use crate::style::KiraStyle as _;
use crate::style::TextSize;
use crate::tokens::{lengths, numbers};

const WIDTH: f32 = 288.0;
const GAP: f32 = 6.0;

#[derive(IntoElement)]
pub struct PointPopover {
    testid: SharedString,
    at: Point<Pixels>,
    flush: bool,
    top: bool,
    inline: bool,
    children: Vec<AnyElement>,
    on_close: Option<Callback>,
}

pub fn point_popover(testid: impl Into<SharedString>, at: Point<Pixels>) -> PointPopover {
    PointPopover {
        testid: testid.into(),
        at,
        flush: false,
        top: true,
        inline: false,
        children: Vec::new(),
        on_close: None,
    }
}

impl PointPopover {
    /// A list popover with its own header, scroll list and footer rows: no padding or gap.
    #[must_use]
    pub fn flush(mut self, on: bool) -> Self {
        self.flush = on;
        self
    }

    #[must_use]
    pub fn top(mut self, on: bool) -> Self {
        self.top = on;
        self
    }

    /// Draws the surface where it stands: the gallery.
    #[must_use]
    pub fn inline(mut self, on: bool) -> Self {
        self.inline = on;
        self
    }

    #[must_use]
    pub fn child(mut self, child: impl IntoElement) -> Self {
        self.children.push(child.into_any_element());
        self
    }

    #[must_use]
    pub fn on_close(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_close = Some(std::rc::Rc::new(f));
        self
    }
}

impl RenderOnce for PointPopover {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let focus = focus_for(
            &SharedString::from(format!("{}:focus", self.testid)),
            window,
            cx,
        );
        let opened = window.use_keyed_state(
            SharedString::from(format!("{}:opened", self.testid)),
            cx,
            |_, _| false,
        );
        if !*opened.read(cx) {
            opened.update(cx, |opened, _| *opened = true);
            let target = focus.clone();
            if !self.inline {
                window.defer(cx, move |window, cx| window.focus(&target, cx));
            }
        }
        let (top, on_key, on_back) = (self.top, self.on_close.clone(), self.on_close);
        let surface = div()
            .id(SharedString::from(format!("{}:surface", self.testid)))
            .track_focus(&focus)
            .flex()
            .flex_col()
            .w(px(WIDTH))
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
                .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                    if let Some(close) = &on_back {
                        close(window, cx);
                    }
                })
                .child(
                    anchored()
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
            self.p(px(lengths::S_3)).gap(px(lengths::S_3))
        }
    }
}

impl<T: gpui::Styled + Sized> Flush for T {}
