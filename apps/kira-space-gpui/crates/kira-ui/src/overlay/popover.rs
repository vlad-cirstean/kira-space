//! A popover opened at a point of the window, as the context menu is. Placement flips and clamps
//! to the window (`anchored`); a backdrop closes it on an outside press and Escape closes it when
//! it is the top layer. The backdrop covers the window, closes on a left, right or middle press
//! and lets it through to what is under it. A popover that holds a draft has a backdrop only as
//! large as the box its host drew it in, and only a left press closes it.
//!
//! `gpui-component`'s `Popover` anchors to a trigger element, not to a point, so a popover opened
//! by a right click or a cell has no trigger to give it.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    Anchor, AnyElement, App, Bounds, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement as _, Pixels, Point, RenderOnce, SharedString, Styled as _, Window, anchored,
    deferred, div, px,
};

use crate::mark::mark;
use crate::overlay::Callback;
use crate::overlay::chrome::open_focus;
use crate::overlay::parts::plain_key;
use crate::overlay::surface::{Surface as _, dismisses, over_window};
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
    above: bool,
    inline: bool,
    holds_draft: bool,
    toggles: Vec<Rc<Cell<Bounds<Pixels>>>>,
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
        above: false,
        inline: false,
        holds_draft: false,
        toggles: Vec::new(),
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
    /// `at` is under the surface: it opens upward, as from a button of the status bar.
    above: val(bool),
    /// Draws the surface where it stands: the gallery.
    inline: val(bool),
    /// It holds typed text or an unapplied selection, which a stray press must not drop: only a
    /// left press inside the host's box closes it.
    holds_draft: val(bool),
    on_close: cb,
});

impl PointPopover {
    /// The live box of a button that toggles this popover, once per such button: the press that
    /// closes it stops there, or the click would open it again.
    #[must_use]
    pub fn toggle(mut self, button: Rc<Cell<Bounds<Pixels>>>) -> Self {
        self.toggles.push(button);
        self
    }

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
        let (toggles, holds_draft) = (self.toggles, self.holds_draft);
        let backdrop = div()
            .id("popover-backdrop")
            .on_any_mouse_down(move |event, window, cx| {
                let left = event.button == MouseButton::Left;
                if !left && (holds_draft || !dismisses(event.button)) {
                    return;
                }
                if let Some(close) = &on_back {
                    close(window, cx);
                }
                // Only a left press becomes the click that would reopen it.
                if left
                    && toggles
                        .iter()
                        .any(|held| held.get().contains(&event.position))
                {
                    cx.stop_propagation();
                }
            })
            .child(
                anchored()
                    .anchor(match (self.above, self.align_end) {
                        (false, false) => Anchor::TopLeft,
                        (false, true) => Anchor::TopRight,
                        (true, false) => Anchor::BottomLeft,
                        (true, true) => Anchor::BottomRight,
                    })
                    .position(self.at)
                    .offset(gpui::point(
                        px(0.0),
                        px(if self.above { -GAP } else { GAP }),
                    ))
                    .snap_to_window_with_margin(px(lengths::S_1))
                    .child(marked),
            );
        let layer = if self.holds_draft {
            backdrop.absolute().inset_0().into_any_element()
        } else {
            over_window(backdrop, window).into_any_element()
        };
        deferred(layer)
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

#[cfg(all(test, feature = "record"))]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use gpui::{
        Context, Modifiers, Render, StatefulInteractiveElement as _, TestAppContext,
        VisualTestContext, point,
    };

    use super::*;
    use crate::mark::record;
    use crate::overlay::menu::Row;
    use crate::overlay::{MenuEntry, context_menu};
    use crate::testing::{click, drawn};

    #[derive(Default)]
    struct Seen {
        closed: Cell<u32>,
        far: Cell<u32>,
        /// Right and middle presses that reached the far button or the toggle.
        aux: Cell<u32>,
    }

    struct Host {
        seen: Rc<Seen>,
        open: bool,
        holds_draft: bool,
        menu: bool,
        indent: f32,
        toggle: Rc<Cell<Bounds<Pixels>>>,
    }

    fn area(id: &'static str) -> gpui::Stateful<gpui::Div> {
        div().id(id).w(px(80.0)).h(px(24.0))
    }

    fn counts_aux(target: gpui::Stateful<gpui::Div>, seen: &Rc<Seen>) -> gpui::Stateful<gpui::Div> {
        let (right, middle) = (seen.clone(), seen.clone());
        target
            .on_mouse_down(MouseButton::Right, move |_, _, _| {
                right.aux.set(right.aux.get() + 1);
            })
            .on_mouse_down(MouseButton::Middle, move |_, _, _| {
                middle.aux.set(middle.aux.get() + 1);
            })
    }

    fn press(cx: &mut VisualTestContext, id: &str, button: MouseButton) {
        let node = drawn(cx, id).unwrap_or_else(|| panic!("{id} is drawn"));
        cx.simulate_mouse_down(node.bounds.center(), button, Modifiers::none());
        cx.simulate_mouse_up(node.bounds.center(), button, Modifiers::none());
        cx.run_until_parked();
    }

    impl Render for Host {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let (held, host, far) = (self.toggle.clone(), cx.entity(), self.seen.clone());
            let toggle =
                counts_aux(area("toggle"), &self.seen).on_click(cx.listener(|this, _, _, cx| {
                    this.open = !this.open;
                    cx.notify();
                }));
            let popover = self.open.then(|| {
                point_popover("p", point(px(200.0), px(100.0)))
                    .width(120.0)
                    .holds_draft(self.holds_draft)
                    .toggle(self.toggle.clone())
                    .on_close(move |_, cx| {
                        host.update(cx, |this, cx| {
                            this.seen.closed.set(this.seen.closed.get() + 1);
                            this.open = false;
                            cx.notify();
                        });
                    })
                    .child(mark("body", area("body")))
            });
            let menu = self.menu.then(|| {
                let entries = vec![MenuEntry::item(Row::new("item", "Item"), |_, _| {})];
                let host = cx.entity();
                context_menu(point(px(210.0), px(110.0)), entries).on_close(move |_, cx| {
                    host.update(cx, |this, cx| {
                        this.menu = false;
                        cx.notify();
                    });
                })
            });
            let small = div()
                .relative()
                .ml(px(self.indent))
                .w(px(120.0))
                .h(px(48.0))
                .on_children_prepainted(move |bounds, _, _| {
                    if let Some(bounds) = bounds.first() {
                        held.set(*bounds);
                    }
                })
                .child(mark("toggle", toggle))
                .child(mark("inside", area("inside")))
                .children(popover)
                .children(menu);
            let outside = counts_aux(area("far"), &self.seen)
                .on_click(move |_, _, _| far.far.set(far.far.get() + 1));
            record::frame(
                div()
                    .size_full()
                    .child(small)
                    .child(div().mt(px(300.0)).child(mark("far", outside))),
            )
        }
    }

    fn open(
        cx: &mut TestAppContext,
        holds_draft: bool,
    ) -> (Rc<Seen>, VisualTestContext, gpui::Entity<Host>) {
        cx.update(|app| {
            gpui_component::init(app);
            app.set_reduce_motion(true);
        });
        record::reset();
        let seen: Rc<Seen> = Rc::default();
        let held = seen.clone();
        let window = cx.add_window(|_, _| Host {
            seen: held,
            open: true,
            holds_draft,
            menu: false,
            indent: 0.0,
            toggle: Rc::default(),
        });
        let Ok(host) = window.root(cx) else {
            panic!("a root view");
        };
        let mut cx = VisualTestContext::from_window(window.into(), cx);
        assert!(drawn(&mut cx, "p").is_some());
        (seen, cx, host)
    }

    #[gpui::test]
    fn a_press_anywhere_outside_closes_it_and_reaches_what_is_under(cx: &mut TestAppContext) {
        let (seen, mut cx, host) = open(cx, false);

        click(&mut cx, "body");
        assert!(drawn(&mut cx, "p").is_some(), "a press inside keeps it");

        click(&mut cx, "far");
        assert!(drawn(&mut cx, "p").is_none());
        assert_eq!((seen.closed.get(), seen.far.get()), (1, 1));

        for indent in [0.0, 40.0] {
            host.update(&mut cx, |this, cx| {
                this.indent = indent;
                cx.notify();
            });
            click(&mut cx, "toggle");
            assert!(drawn(&mut cx, "p").is_some(), "the toggle opens it");
            click(&mut cx, "toggle");
            assert!(drawn(&mut cx, "p").is_none(), "and keeps it closed");
        }

        click(&mut cx, "toggle");
        host.update(&mut cx, |this, cx| {
            this.menu = true;
            cx.notify();
        });
        click(&mut cx, "menu-item-item");
        assert!(
            drawn(&mut cx, "p").is_some(),
            "a menu over it takes the press"
        );

        let reached = seen.far.get();
        host.update(&mut cx, |this, cx| {
            this.menu = true;
            cx.notify();
        });
        assert!(drawn(&mut cx, "context-menu").is_some());
        click(&mut cx, "far");
        assert!(
            drawn(&mut cx, "context-menu").is_none(),
            "a menu closes too"
        );
        assert!(drawn(&mut cx, "p").is_some() && seen.far.get() == reached);
    }

    #[gpui::test]
    fn a_right_or_middle_press_outside_closes_it_too(cx: &mut TestAppContext) {
        let (seen, mut cx, host) = open(cx, false);
        let show = |cx: &mut VisualTestContext, menu: bool| {
            host.update(cx, |this, cx| {
                this.open = true;
                this.menu = menu;
                cx.notify();
            });
            assert!(drawn(cx, "p").is_some());
        };

        for button in [MouseButton::Right, MouseButton::Middle] {
            let (closed, aux) = (seen.closed.get(), seen.aux.get());
            show(&mut cx, false);
            press(&mut cx, "body", button);
            assert!(drawn(&mut cx, "p").is_some(), "{button:?} inside keeps it");

            press(&mut cx, "far", button);
            assert!(drawn(&mut cx, "p").is_none(), "{button:?} outside");

            show(&mut cx, false);
            press(&mut cx, "toggle", button);
            assert!(drawn(&mut cx, "p").is_none(), "{button:?} on the toggle");
            assert_eq!(seen.closed.get(), closed + 2);
            assert_eq!(seen.aux.get(), aux + 2, "both targets get the press");

            show(&mut cx, true);
            press(&mut cx, "far", button);
            assert!(drawn(&mut cx, "context-menu").is_none(), "{button:?} menu");
            assert!(drawn(&mut cx, "p").is_some(), "the menu took the press");
            assert_eq!(seen.aux.get(), aux + 2);
        }
    }

    #[gpui::test]
    fn a_draft_is_dropped_only_by_a_press_inside_the_host(cx: &mut TestAppContext) {
        let (seen, mut cx, _) = open(cx, true);

        click(&mut cx, "far");
        assert!(drawn(&mut cx, "p").is_some());
        for button in [MouseButton::Right, MouseButton::Middle] {
            press(&mut cx, "far", button);
            press(&mut cx, "inside", button);
            assert!(drawn(&mut cx, "p").is_some(), "{button:?} keeps a draft");
        }
        click(&mut cx, "inside");
        assert!(drawn(&mut cx, "p").is_none());
        assert_eq!(seen.closed.get(), 1);
    }
}
