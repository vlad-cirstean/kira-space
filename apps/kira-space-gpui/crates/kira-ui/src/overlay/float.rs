//! The one base of everything that lies over the page: its drawing order, its place, its
//! backdrop and outside press, its Escape, and its place in the window's `LayerStack`.
//!
//! One press or one Escape dismisses the top layer only. A layer is top while nothing lies over it
//! in the stack and no `gpui-component` popup (a select, a combobox, a date picker) has opened
//! above it since it was first drawn.
//!
//! A widget whose host holds a `LayerSlot` for it is told whether it is top. Any other one that
//! can close joins the stack by itself, a dialog no host holds included: it remembers the focused
//! element when first drawn, and once it is no longer drawn it leaves the stack and hands the focus
//! back, unless the press or the host has put it elsewhere.
//!
//! A popover, menu or list that was open when a dialog appeared draws under that dialog.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    Anchor, Anchored, AnyElement, App, Bounds, Context, Deferred, Entity, FocusHandle,
    InteractiveElement, IntoElement, MouseButton, ParentElement as _, Pixels, Point, RenderOnce,
    SharedString, Styled, Window, anchored, deferred, div, px,
};
use gpui_base::{DeferredPopover, GlobalState};

use crate::overlay::Callback;
use crate::overlay::layers::{FocusReturn, LayerId, LayerStack};
use crate::overlay::parts::plain_key;
use crate::overlay::tooltip::cover;
use crate::tokens::numbers;

/// What lies over what.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Order {
    Popover,
    Menu,
    /// A suggestion or result list, over the dialog whose field it completes.
    List,
    Dialog,
    /// A dialog's own question, over that dialog.
    Raised,
    /// The corner column of notices.
    Notice,
    /// Tooltips and hover cards.
    Tip,
    /// What was open when a dialog opened over it: under that dialog's scrim.
    Covered,
}

impl Order {
    fn priority(self) -> usize {
        match self {
            Self::Popover | Self::Notice | Self::Tip => numbers::Z_POPOVER as usize,
            Self::Menu => numbers::Z_MENU as usize,
            Self::List => numbers::Z_AUTOCOMPLETE as usize,
            Self::Dialog => numbers::Z_DIALOG as usize,
            Self::Raised => numbers::Z_DIALOG as usize + 1,
            Self::Covered => numbers::Z_DIALOG as usize - 1,
        }
    }
}

/// `child` drawn over the page, in `order`.
pub fn raised(order: Order, child: impl IntoElement) -> Deferred {
    let drawn = deferred(child).priority(order.priority());
    match order {
        // GPUI draws a deferred inside a deferred in a later round: over the dialog deferred first.
        Order::Raised => deferred(drawn).priority(order.priority()),
        _ => drawn,
    }
}

/// [`raised`], `steps` above its order: one level of a submenu over the one that opened it.
pub(crate) fn raised_above(order: Order, steps: usize, child: impl IntoElement) -> Deferred {
    deferred(child).priority(order.priority() + steps)
}

/// Where it is drawn, slid to stay `margin` inside the window.
pub(crate) fn snapped(margin: Pixels) -> Anchored {
    anchored().snap_to_window_with_margin(margin)
}

/// `corner` at `point` of the window, slid to stay `margin` inside it.
pub(crate) fn anchored_at(point: Point<Pixels>, corner: Anchor, margin: Pixels) -> Anchored {
    snapped(margin).anchor(corner).position(point)
}

/// Beside the box it is drawn in, as a submenu is. `flip` pins its right edge instead, `width`
/// along, so a surface wider than that box grows away from what opened it.
pub(crate) fn beside(flip: bool, width: Pixels, margin: Pixels) -> Anchored {
    let placed = anchored().snap_to_window_with_margin(margin);
    if flip {
        placed
            .anchor(Anchor::TopRight)
            .offset(gpui::point(width, px(0.0)))
    } else {
        placed
    }
}

/// `child` drawn from the window's origin, however small the box of the view that hosts it. Goes
/// under [`raised`].
pub(crate) fn at_origin(child: impl IntoElement) -> Anchored {
    anchored().position(Point::default()).child(child)
}

/// `layer` sized to the window, at its origin.
pub(crate) fn over_window<E: Styled + IntoElement>(layer: E, window: &Window) -> Anchored {
    let viewport = window.viewport_size();
    at_origin(layer.w(viewport.width).h(viewport.height))
}

/// The buttons whose press outside a layer dismisses it.
fn dismisses(button: MouseButton) -> bool {
    matches!(
        button,
        MouseButton::Left | MouseButton::Right | MouseButton::Middle
    )
}

/// The token a popup the library does not register holds while it is open, so the layers under it
/// leave presses and Escape to it.
pub fn popup_token(cx: &mut App) -> DeferredPopover {
    GlobalState::init(cx);
    GlobalState::register_deferred_popover(cx)
}

/// What a dismissal does with what the popover holds.
pub enum Draft {
    /// Nothing typed that matters, such as a search query.
    None,
    /// The host stores it on close and shows it again at the next opening.
    Kept,
    /// Closing applies it.
    Commits,
    /// Closing asks first when `dirty`; the callback is the host's discard question.
    Asks { dirty: bool, on_discard: Callback },
}

/// What an Escape, a close button or an outside press does to a layer holding unsaved edits or not.
pub(crate) fn closer(
    dirty: bool,
    on_close: Option<Callback>,
    on_discard: Option<Callback>,
) -> Callback {
    Rc::new(move |window, cx| {
        let target = if dirty {
            on_discard.as_ref().or(on_close.as_ref())
        } else {
            on_close.as_ref()
        };
        if let Some(f) = target {
            f(window, cx);
        }
    })
}

/// How a layer meets the stack.
pub(crate) enum Hosting {
    /// Drawn in place or with no way to close: not a layer.
    Bare,
    /// A host holds its slot and says whether it is top.
    Told(bool),
    /// It joins the stack itself.
    Own,
}

struct LayerState {
    stack: Entity<LayerStack>,
    /// Set once it has joined.
    id: Option<LayerId>,
    hosted: bool,
    /// The stack's and the library popups' order when it was first drawn.
    since: u64,
    /// Set on a dialog: its place among the drawn ones.
    dialog: Option<u64>,
    popups: u64,
}

impl LayerState {
    fn is_top(&self, cx: &App) -> bool {
        if GlobalState::has_deferred_popover_since(self.popups, cx) {
            return false;
        }
        let stack = self.stack.read(cx);
        if self.hosted {
            !stack.has_own_since(self.since)
        } else {
            self.id.is_none_or(|id| stack.is_top(id))
        }
    }

    fn leave(&mut self, takes_focus: bool, window: &mut Window, cx: &mut App) {
        let Some(id) = self.id.take() else {
            return;
        };
        let back = self.stack.update(cx, |stack, cx| {
            cx.notify();
            stack.close(id)
        });
        let Some(back) = back.filter(|_| takes_focus) else {
            return;
        };
        window.defer(cx, move |window, cx| {
            let elsewhere = window
                .focused(cx)
                .is_some_and(|held| held.is_rendered(window));
            if !elsewhere {
                back.restore(window, cx, |_, _| {});
            }
        });
    }
}

/// What an outside press may do to a layer besides dismissing it.
#[derive(Default)]
pub(crate) struct Outside {
    /// Buttons that toggle the layer: the press that dismisses it stops there.
    pub toggles: Vec<Rc<Cell<Bounds<Pixels>>>>,
    /// Boxes a press inside neither dismisses nor stops: the field a list belongs to.
    pub keeps: Vec<Rc<Cell<Bounds<Pixels>>>>,
}

/// One drawn layer's place in its window.
#[derive(Clone)]
pub(crate) struct Layer {
    state: Option<Entity<LayerState>>,
    told: bool,
}

impl Layer {
    /// The layer `key` of this draw. `takes_focus` hands the focus back when it leaves;
    /// `initial` takes the focus at the first draw.
    pub(crate) fn hold(
        key: &SharedString,
        hosting: Hosting,
        takes_focus: bool,
        initial: Option<FocusHandle>,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
        let (told, own) = match hosting {
            Hosting::Bare => {
                return Self {
                    state: None,
                    told: true,
                };
            }
            Hosting::Told(top) => (top, false),
            Hosting::Own => (true, true),
        };
        let key = SharedString::from(format!("{key}:layer"));
        let state = window.use_keyed_state(key, cx, |window, cx: &mut Context<LayerState>| {
            let stack = LayerStack::of(window, cx);
            let popups = GlobalState::popover_mark(cx);
            let since = stack.read(cx).mark();
            // Opening a layer hides the tooltips under it.
            cover();
            if own {
                // Taken before any focus moves; pushed after the draw, which may not notify.
                let opener = FocusReturn::capture(window, cx);
                let this = cx.weak_entity();
                window.defer(cx, move |_, cx| {
                    this.update(cx, |state, cx| {
                        let id = state.stack.update(cx, |stack, cx| {
                            cx.notify();
                            stack.push_own(opener, takes_focus)
                        });
                        state.id = Some(id);
                    })
                    .ok();
                });
                cx.on_release_in(window, move |state, window, cx| {
                    state.leave(takes_focus, window, cx);
                })
                .detach();
            }
            if let Some(focus) = initial {
                window.defer(cx, move |window, cx| window.focus(&focus, cx));
            }
            LayerState {
                stack,
                id: None,
                hosted: !own,
                since,
                dialog: None,
                popups,
            }
        });
        Self {
            state: Some(state),
            told,
        }
    }

    /// Marks the layer as a dialog: whatever was open before it now draws under it.
    pub(crate) fn covers(&self, window: &mut Window, cx: &mut App) {
        let Some(state) = self.state.as_ref() else {
            return;
        };
        if state.read(cx).dialog.is_some() {
            return;
        }
        state.update(cx, |state, cx| {
            state.dialog = Some(state.stack.update(cx, |stack, _| stack.add_dialog()));
            cx.on_release_in(window, |state, window, cx| {
                if let Some(at) = state.dialog {
                    state.stack.update(cx, |stack, _| stack.remove_dialog(at));
                    window.refresh();
                }
            })
            .detach();
        });
        // What it covers was drawn before it, in its own order.
        window.defer(cx, |window, _| window.refresh());
    }

    /// `order`, or under the dialog that has opened over the layer since.
    fn order_of(&self, order: Order, cx: &App) -> Order {
        let covered = matches!(order, Order::Popover | Order::Menu | Order::List)
            && self.state.as_ref().is_some_and(|state| {
                let state = state.read(cx);
                state.stack.read(cx).dialog_since(state.since)
            });
        if covered { Order::Covered } else { order }
    }

    /// Ask when the event arrives, not at draw time: what lies above may have changed since.
    pub(crate) fn is_top(&self, cx: &App) -> bool {
        self.told
            && self
                .state
                .as_ref()
                .is_none_or(|state| state.read(cx).is_top(cx))
    }

    /// Lets an outside press on `backdrop` close the layer.
    pub(crate) fn dismissed_on<E: InteractiveElement>(
        &self,
        backdrop: E,
        outside: Outside,
        close: Callback,
    ) -> E {
        // Asked in the capture phase, before any layer's close can make the next one top.
        let armed = Rc::new(Cell::new(false));
        let (layer, set) = (self.clone(), armed.clone());
        backdrop
            .capture_any_mouse_down(move |_, _, cx| set.set(layer.is_top(cx)))
            .on_any_mouse_down(move |event, window, cx| {
                let left = event.button == MouseButton::Left;
                if !armed.replace(false) || !dismisses(event.button) {
                    return;
                }
                let inside = |held: &Rc<Cell<Bounds<Pixels>>>| held.get().contains(&event.position);
                if outside.keeps.iter().any(inside) {
                    return;
                }
                close(window, cx);
                // Only a left press becomes the click that would reopen it.
                if left && outside.toggles.iter().any(inside) {
                    cx.stop_propagation();
                }
            })
    }
}

/// Where a floating surface goes.
#[derive(Clone, Copy, Debug)]
pub enum Place {
    /// `corner` of the surface at `point` of the window, moved down by `gap`. With `margin` it is
    /// slid to stay that far inside the window, else it flips about the point.
    At {
        point: Point<Pixels>,
        corner: Anchor,
        gap: Pixels,
        margin: Option<Pixels>,
    },
    /// Under the `relative` box it is a child of, `inset` from its left.
    Under { inset: Pixels },
}

/// What an outside press does.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Press {
    /// Closes and goes on to what is under it: popovers, pickers, lists.
    #[default]
    Through,
    /// Closes and stops: menus.
    Swallow,
}

/// A surface over the page. Without `on_close` it only draws in its order and place.
#[derive(IntoElement)]
pub struct Float {
    id: SharedString,
    order: Order,
    place: Place,
    press: Press,
    pub(crate) outside: Outside,
    draft: Draft,
    pub(crate) initial_focus: Option<FocusHandle>,
    on_close: Option<Callback>,
    inline: bool,
    /// Cleared for a list, which leaves the focus in its field.
    pub(crate) takes_focus: bool,
    /// Cleared where the surface has its own Escape.
    pub(crate) escape: bool,
    /// Set by a widget that asks the layer itself, as a menu does at each key.
    pub(crate) layer: Option<Layer>,
    pub(crate) backdrop_id: &'static str,
    child: Option<AnyElement>,
}

/// `id` names the layer within the element that draws it.
pub fn float(id: impl Into<SharedString>, order: Order, place: Place) -> Float {
    Float {
        id: id.into(),
        order,
        place,
        press: Press::Through,
        outside: Outside::default(),
        draft: Draft::None,
        initial_focus: None,
        on_close: None,
        inline: false,
        takes_focus: true,
        escape: true,
        layer: None,
        backdrop_id: "popover-backdrop",
        child: None,
    }
}

impl Float {
    #[must_use]
    pub fn press(mut self, press: Press) -> Self {
        self.press = press;
        self
    }

    /// The live box of a button that toggles this surface, once per such button.
    #[must_use]
    pub fn toggle(mut self, button: Rc<Cell<Bounds<Pixels>>>) -> Self {
        self.outside.toggles.push(button);
        self
    }

    #[must_use]
    pub fn draft(mut self, draft: Draft) -> Self {
        self.draft = draft;
        self
    }

    /// Takes the focus at the first draw.
    #[must_use]
    pub fn initial_focus(mut self, handle: &FocusHandle) -> Self {
        self.initial_focus = Some(handle.clone());
        self
    }

    /// Escape and an outside press; the host closes it and draws it no more.
    #[must_use]
    pub fn on_close(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_close = Some(Rc::new(f));
        self
    }

    pub(crate) fn closes(mut self, on_close: Option<Callback>) -> Self {
        self.on_close = on_close;
        self
    }

    /// Draws the child where it stands: the gallery.
    #[must_use]
    pub fn inline(mut self, inline: bool) -> Self {
        self.inline = inline;
        self
    }

    /// The surface. It takes no press through itself: give it `occlude`.
    #[must_use]
    pub fn child(mut self, child: impl IntoElement) -> Self {
        self.child = Some(child.into_any_element());
        self
    }
}

impl RenderOnce for Float {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let child = self.child.unwrap_or_else(|| gpui::Empty.into_any_element());
        if self.inline {
            return child;
        }
        let close = self.on_close.map(|on_close| match self.draft {
            Draft::Asks { dirty, on_discard } => closer(dirty, Some(on_close), Some(on_discard)),
            Draft::None | Draft::Kept | Draft::Commits => on_close,
        });
        let layer = self.layer.unwrap_or_else(|| {
            let hosting = if close.is_some() {
                Hosting::Own
            } else {
                Hosting::Bare
            };
            Layer::hold(
                &self.id,
                hosting,
                self.takes_focus,
                self.initial_focus,
                window,
                cx,
            )
        });
        let order = layer.order_of(self.order, cx);
        let surface = match close.clone().filter(|_| self.escape) {
            Some(close) => {
                let layer = layer.clone();
                div()
                    .on_key_down(move |event, window, cx| {
                        if plain_key(event) == Some("escape") && layer.is_top(cx) {
                            cx.stop_propagation();
                            close(window, cx);
                        }
                    })
                    .child(child)
                    .into_any_element()
            }
            None => child,
        };
        let backdrop = close.map(|close| {
            let backdrop = div().id(self.backdrop_id);
            let backdrop = match self.press {
                Press::Through => backdrop,
                Press::Swallow => backdrop.occlude(),
            };
            layer.dismissed_on(backdrop, self.outside, close)
        });
        match self.place {
            Place::At {
                point,
                corner,
                gap,
                margin,
            } => {
                let placed = anchored()
                    .anchor(corner)
                    .position(point)
                    .offset(gpui::point(px(0.0), gap));
                let placed = match margin {
                    Some(margin) => placed.snap_to_window_with_margin(margin),
                    None => placed,
                }
                .child(surface);
                match backdrop {
                    Some(backdrop) => raised(order, over_window(backdrop.child(placed), window))
                        .into_any_element(),
                    None => raised(order, placed).into_any_element(),
                }
            }
            Place::Under { inset } => {
                let held = div()
                    .children(backdrop.map(|backdrop| over_window(backdrop, window)))
                    .child(surface);
                div()
                    .absolute()
                    .top_full()
                    .left(inset)
                    .child(raised(order, held))
                    .into_any_element()
            }
        }
    }
}

#[cfg(all(test, feature = "record"))]
mod tests {
    use gpui::{AppContext as _, Render, TestAppContext, VisualTestContext, point};
    use gpui_component::select::{Select, SelectState};

    use super::*;
    use crate::mark::{mark, record};
    use crate::overlay::point_popover;
    use crate::testing::{click, drawn};

    struct Host {
        /// The popovers shown, lowest first.
        open: Vec<&'static str>,
        /// Off: the view that draws the popovers is gone, with no close.
        shown: bool,
        field: FocusHandle,
        other: FocusHandle,
        select: Entity<SelectState<Vec<SharedString>>>,
    }

    fn field(id: &'static str, focus: &FocusHandle) -> gpui::Stateful<gpui::Div> {
        div().id(id).track_focus(focus).w(px(80.0)).h(px(24.0))
    }

    impl Render for Host {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let open = self.open.clone().into_iter().filter(|_| self.shown);
            let popovers = open.enumerate().map(|(at, id)| {
                let host = cx.entity();
                let x = 200.0 + 200.0 * at as f32;
                let body = if id == "p" {
                    div()
                        .w(px(100.0))
                        .child(mark("body", div().child(Select::new(&self.select))))
                } else {
                    div().h(px(24.0))
                };
                point_popover(id, point(px(x), px(100.0)))
                    .width(160.0)
                    .on_close(move |_, cx| {
                        host.update(cx, |this, cx| {
                            this.open.retain(|open| *open != id);
                            cx.notify();
                        });
                    })
                    .child(body)
            });
            record::frame(
                div()
                    .size_full()
                    .child(mark("field", field("field", &self.field)))
                    .children(popovers)
                    .child(
                        div()
                            .mt(px(400.0))
                            .child(mark("other", field("other", &self.other))),
                    ),
            )
        }
    }

    fn open(cx: &mut TestAppContext) -> (VisualTestContext, Entity<Host>) {
        cx.update(|app| {
            gpui_component::init(app);
            app.set_reduce_motion(true);
        });
        record::reset();
        let window = cx.add_window(|window, cx| {
            let items: Vec<SharedString> = vec!["a".into(), "b".into()];
            Host {
                open: Vec::new(),
                shown: true,
                field: cx.focus_handle(),
                other: cx.focus_handle(),
                select: cx.new(|cx| SelectState::new(items, None, window, cx)),
            }
        });
        let Ok(host) = window.root(cx) else {
            panic!("a root view");
        };
        let mut cx = VisualTestContext::from_window(window.into(), cx);
        click(&mut cx, "field");
        (cx, host)
    }

    fn show(cx: &mut VisualTestContext, host: &Entity<Host>, open: &[&'static str]) {
        host.update(cx, |this, cx| {
            this.open = open.to_vec();
            cx.notify();
        });
        for id in open {
            assert!(drawn(cx, id).is_some(), "{id}");
        }
        cx.run_until_parked();
    }

    fn open_now(cx: &mut VisualTestContext, host: &Entity<Host>) -> Vec<&'static str> {
        drawn(cx, "field");
        host.read_with(cx, |host, _| host.open.clone())
    }

    fn focus_is(
        cx: &mut VisualTestContext,
        handle: impl Fn(&Host) -> &FocusHandle,
        host: &Entity<Host>,
    ) -> bool {
        drawn(cx, "field");
        cx.update(|window, cx| handle(host.read(cx)).is_focused(window))
    }

    #[gpui::test]
    fn one_press_or_escape_closes_the_top_layer_only(cx: &mut TestAppContext) {
        let (mut cx, host) = open(cx);

        show(&mut cx, &host, &["p"]);
        show(&mut cx, &host, &["p", "q"]);
        click(&mut cx, "other");
        assert_eq!(open_now(&mut cx, &host), ["p"]);
        click(&mut cx, "other");
        assert!(open_now(&mut cx, &host).is_empty());

        click(&mut cx, "field");
        show(&mut cx, &host, &["p"]);
        show(&mut cx, &host, &["p", "q"]);
        cx.simulate_keystrokes("escape");
        assert_eq!(open_now(&mut cx, &host), ["p"]);
        cx.simulate_keystrokes("escape");
        assert!(open_now(&mut cx, &host).is_empty());
        assert!(
            focus_is(&mut cx, |host| &host.field, &host),
            "focus goes back to what opened them"
        );
    }

    #[gpui::test]
    fn a_press_that_moved_the_focus_keeps_it(cx: &mut TestAppContext) {
        let (mut cx, host) = open(cx);
        show(&mut cx, &host, &["q"]);
        click(&mut cx, "other");
        assert!(open_now(&mut cx, &host).is_empty());
        assert!(focus_is(&mut cx, |host| &host.other, &host));
    }

    #[gpui::test]
    fn a_select_open_in_a_popover_closes_alone(cx: &mut TestAppContext) {
        let (mut cx, host) = open(cx);
        show(&mut cx, &host, &["p"]);

        click(&mut cx, "body");
        click(&mut cx, "other");
        assert_eq!(open_now(&mut cx, &host), ["p"], "the select took the press");
        click(&mut cx, "other");
        assert!(open_now(&mut cx, &host).is_empty());

        show(&mut cx, &host, &["p"]);
        click(&mut cx, "body");
        cx.simulate_keystrokes("escape");
        assert_eq!(open_now(&mut cx, &host), ["p"], "the select took the key");
    }

    #[gpui::test]
    fn a_layer_leaves_the_stack_with_the_view_that_drew_it(cx: &mut TestAppContext) {
        let (mut cx, host) = open(cx);
        show(&mut cx, &host, &["p", "q"]);
        // Held, or the window would hand out a fresh, empty stack once the layers are gone.
        let stack = cx.update(|window, cx| LayerStack::of(window, cx));
        assert_eq!(stack.read_with(&cx, |stack, _| stack.len()), 2);
        host.update(&mut cx, |this, cx| {
            this.shown = false;
            cx.notify();
        });
        drawn(&mut cx, "field");
        assert_eq!(stack.read_with(&cx, |stack, _| stack.len()), 0);
        assert!(focus_is(&mut cx, |host| &host.field, &host));
    }
}
