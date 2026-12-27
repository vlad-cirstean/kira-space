//! The two opt-in dialog modes: the chord guard of a prompt and the edge handles of a resizable
//! dialog.

use std::time::Duration;

use gpui::{
    AnyElement, App, AppContext as _, Context, Empty, Entity, InteractiveElement as _, IntoElement,
    KeyDownEvent, Modifiers, MouseButton, MouseDownEvent, ParentElement as _, Pixels, Point, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, Task, Window, div,
    px,
};

use crate::controls::focus_for;
use crate::mark::{Widget, mark};
use crate::style::FocusRing as _;
use crate::tokens::lengths;

/// How long a prompt swallows Mod+Enter and Mod+Backspace after it opened.
const CHORD_GRACE: Duration = Duration::from_millis(700);

/// A prompt can open while the user is mid-chord elsewhere: Mod+Enter and Mod+Backspace answer it,
/// so both wait out the grace and need a Mod press that started after it opened.
pub(super) struct ChordGuard {
    armed: bool,
    mod_down: bool,
    mod_seen: bool,
    top: bool,
    _grace: Task<()>,
    _keys: Subscription,
}

impl ChordGuard {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let grace = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(CHORD_GRACE).await;
            this.update(cx, |guard, cx| {
                guard.armed = true;
                cx.notify();
            })
            .ok();
        });
        let (this, home) = (cx.weak_entity(), window.window_handle());
        // Before key bindings, which would run the chord's action.
        let keys = cx.intercept_keystrokes(move |event, window, cx| {
            let key = &event.keystroke;
            if window.window_handle() != home
                || !key.modifiers.secondary(cx)
                || !matches!(key.key.as_str(), "enter" | "backspace")
            {
                return;
            }
            let blocked = this
                .upgrade()
                .map(|guard| guard.read(cx))
                .is_some_and(|guard| guard.top && !(guard.armed && guard.mod_seen));
            if blocked {
                cx.stop_propagation();
            }
        });
        Self {
            armed: false,
            mod_down: window.modifiers().secondary(cx),
            mod_seen: false,
            top: true,
            _grace: grace,
            _keys: keys,
        }
    }

    pub(super) fn keep(
        key: &SharedString,
        top: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> Entity<Self> {
        let guard =
            window.use_keyed_state(SharedString::from(format!("{key}:chords")), cx, Self::new);
        guard.update(cx, |guard, _| guard.top = top);
        guard
    }

    pub(super) fn armed(&self) -> bool {
        self.armed
    }

    pub(super) fn modifiers(&mut self, modifiers: Modifiers, cx: &App) {
        let down = modifiers.secondary(cx);
        self.mod_seen |= down && !self.mod_down;
        self.mod_down = down;
    }
}

const MIN_WIDTH: f32 = 320.0;
const MIN_HEIGHT: f32 = 240.0;
/// The share of the window a dialog may take, as its `max_w` and `max_h`.
pub(super) const MAX_WIDTH_RATIO: f32 = 0.9;
pub(super) const MAX_HEIGHT_RATIO: f32 = 0.8;
const HANDLE: f32 = 6.0;
const KEY_STEP: f32 = 32.0;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Edge {
    Right,
    Bottom,
}

/// The size the user dragged to; `None` keeps the dialog's own.
#[derive(Clone, Copy, Default)]
pub(super) struct Size {
    pub width: Option<f32>,
    pub height: Option<f32>,
}

pub(super) struct Dragged {
    pub size: Size,
    /// The size a running resize started from.
    before: Option<Size>,
    /// The extent of the dragged axis and the pointer, as the press found them.
    grab: (f32, Point<Pixels>),
    _activation: Subscription,
}

impl Dragged {
    pub(super) fn keep(key: &SharedString, window: &mut Window, cx: &mut App) -> Entity<Self> {
        window.use_keyed_state(
            SharedString::from(format!("{key}:size")),
            cx,
            |window, cx| Self {
                size: Size::default(),
                before: None,
                grab: (0.0, Point::default()),
                // A release can vanish with the window itself, so leaving it ends the drag.
                _activation: cx.observe_window_activation(window, |this: &mut Self, window, cx| {
                    // Another drag in the dialog is not this one's to undo.
                    if !window.is_window_active()
                        && cx.has_active_drag()
                        && let Some(before) = this.before.take()
                    {
                        cx.stop_active_drag(window);
                        this.size = before;
                        cx.notify();
                    }
                }),
            },
        )
    }

    /// The dialog is centred, so an edge moves by half the size change.
    pub(super) fn drag_to(&mut self, edge: Edge, at: Point<Pixels>, window: &Window) {
        let (extent, from) = self.grab;
        let moved = match edge {
            Edge::Right => at.x - from.x,
            Edge::Bottom => at.y - from.y,
        };
        self.set(edge, extent + 2.0 * f32::from(moved), window);
    }

    /// Stores `size` for the axis of `edge`, within the bounds.
    pub(super) fn set(&mut self, edge: Edge, size: f32, window: &Window) {
        let viewport = window.viewport_size();
        let (slot, min, max) = match edge {
            Edge::Right => (
                &mut self.size.width,
                MIN_WIDTH,
                f32::from(viewport.width) * MAX_WIDTH_RATIO,
            ),
            Edge::Bottom => (
                &mut self.size.height,
                MIN_HEIGHT,
                f32::from(viewport.height) * MAX_HEIGHT_RATIO,
            ),
        };
        *slot = Some(size.min(max).max(min));
    }
}

/// One edge handle. `current` is the size its arrow keys step from.
pub(super) fn handle(
    edge: Edge,
    label: SharedString,
    current: f32,
    state: &Entity<Dragged>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let testid: SharedString = match edge {
        Edge::Right => "dialog-resize-x".into(),
        Edge::Bottom => "dialog-resize-y".into(),
    };
    let focus = focus_for(&testid, window, cx);
    let (state, started, pressed) = (state.clone(), state.clone(), state.clone());
    let (dropped, dropped_out) = (state.clone(), state.clone());
    let el = div()
        .id(testid.clone())
        .absolute()
        .track_focus(&focus)
        .focus_ring()
        .on_mouse_down(MouseButton::Left, move |event: &MouseDownEvent, _, cx| {
            pressed.update(cx, |state, _| state.grab = (current, event.position));
        })
        .on_drag(edge, move |_, _, _, cx| {
            started.update(cx, |state, _| state.before = Some(state.size));
            cx.new(|_| Empty)
        })
        .on_mouse_up(MouseButton::Left, move |_, _, cx| {
            dropped.update(cx, |state, _| state.before = None);
        })
        .on_mouse_up_out(MouseButton::Left, move |_, _, cx| {
            dropped_out.update(cx, |state, _| state.before = None);
        })
        .on_key_down(move |event: &KeyDownEvent, window, cx| {
            let step = match (edge, event.keystroke.key.as_str()) {
                (Edge::Right, "right") | (Edge::Bottom, "down") => KEY_STEP,
                (Edge::Right, "left") | (Edge::Bottom, "up") => -KEY_STEP,
                _ => return,
            };
            cx.stop_propagation();
            state.update(cx, |state, cx| {
                state.set(edge, current + step, window);
                cx.notify();
            });
        });
    let el = match edge {
        Edge::Right => el
            .top_0()
            .bottom_0()
            .right_0()
            .w(px(HANDLE))
            .cursor_col_resize(),
        Edge::Bottom => el
            .left_0()
            .right_0()
            .bottom_0()
            .h(px(HANDLE))
            .cursor_row_resize(),
    };
    let viewport = window.viewport_size();
    let (min, max) = match edge {
        Edge::Right => (MIN_WIDTH, f32::from(viewport.width) * MAX_WIDTH_RATIO),
        Edge::Bottom => (MIN_HEIGHT, f32::from(viewport.height) * MAX_HEIGHT_RATIO),
    };
    mark(testid, el.rounded(px(lengths::S_1)).child(Empty))
        .data("valuenow", current.round().to_string())
        .data("valuemin", min.round().to_string())
        .data("valuemax", max.round().to_string())
        .focus(&focus)
        .widget(Widget {
            role: Some(Role::Splitter),
            label: Some(label),
            ..Widget::default()
        })
        .into_any_element()
}

#[cfg(all(test, feature = "record"))]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;
    use std::time::Duration;

    use gpui::{
        AppContext as _, Context, Empty, InteractiveElement as _, IntoElement, KeyDownEvent,
        Modifiers, MouseButton, ParentElement as _, Render, StatefulInteractiveElement as _,
        Styled as _, TestAppContext, Window, div, point, px,
    };

    use crate::mark::mark;
    use crate::mark::record::{self, find};
    use crate::overlay::dialog::dialog;

    /// Counts the keys that get past the dialog to its parent.
    struct Host {
        keys: Rc<Cell<u32>>,
        closed: Rc<Cell<u32>>,
    }

    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let (keys, closed) = (self.keys.clone(), self.closed.clone());
            record::frame(
                div()
                    .size_full()
                    .on_key_down(move |event: &KeyDownEvent, _, _| {
                        if event.keystroke.key == "enter" {
                            keys.set(keys.get() + 1);
                        }
                    })
                    .child(
                        dialog("d", "Title", "Close")
                            .prompt(true)
                            .resizable("Width", "Height")
                            .body(mark(
                                "other-drag",
                                div()
                                    .id("other-drag")
                                    .size(px(40.0))
                                    .on_drag((), |_, _, _, cx| cx.new(|_| Empty)),
                            ))
                            .on_close(move |_, _| closed.set(closed.get() + 1)),
                    ),
            )
        }
    }

    #[gpui::test]
    fn a_prompt_waits_for_a_fresh_chord_and_its_edge_resizes_it_from_the_centre(
        cx: &mut TestAppContext,
    ) {
        cx.update(|app| {
            app.set_reduce_motion(true);
            gpui_component::init(app);
        });
        let held = cx.update(|app| Modifiers::secondary_key(app));
        record::reset();
        let (keys, closed) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
        let (seen, shut) = (keys.clone(), closed.clone());
        let (_, cx) = cx.add_window_view(move |_, _| Host {
            keys: seen,
            closed: shut,
        });
        cx.run_until_parked();

        cx.simulate_modifiers_change(held);
        cx.simulate_keystrokes("secondary-enter");
        assert_eq!(keys.get(), 0, "inside the grace");
        cx.simulate_modifiers_change(Modifiers::none());
        cx.executor().advance_clock(Duration::from_millis(700));
        cx.run_until_parked();
        cx.simulate_modifiers_change(held);
        cx.simulate_keystrokes("secondary-enter");
        assert_eq!(keys.get(), 1);

        cx.simulate_keystrokes("escape");
        assert_eq!(closed.get(), 0);
        cx.simulate_keystrokes("shift-escape");
        assert_eq!(closed.get(), 1);

        let edge = find(&record::tree(), "dialog-resize-x")
            .expect("handle")
            .bounds;
        let from = edge.center();
        let to = point(from.x + px(60.0), from.y);
        cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
        cx.simulate_mouse_move(
            from + point(px(10.0), px(0.0)),
            MouseButton::Left,
            Modifiers::none(),
        );
        cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::none());
        cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
        cx.run_until_parked();
        let moved = find(&record::tree(), "dialog-resize-x")
            .expect("handle")
            .bounds;
        assert!(
            (moved.center().x - to.x).abs() <= px(1.0),
            "{moved:?} {to:?}"
        );

        // Leaving the window in another drag keeps the size of the finished resize.
        let other = find(&record::tree(), "other-drag")
            .expect("other drag")
            .bounds
            .center();
        cx.update(|window, _| window.activate_window());
        cx.run_until_parked();
        cx.simulate_mouse_down(other, MouseButton::Left, Modifiers::none());
        cx.simulate_mouse_move(
            other + point(px(12.0), px(0.0)),
            MouseButton::Left,
            Modifiers::none(),
        );
        assert!(cx.update(|_, app| app.has_active_drag()));
        cx.deactivate_window();
        cx.run_until_parked();
        let kept = find(&record::tree(), "dialog-resize-x")
            .expect("handle")
            .bounds;
        assert!((kept.center().x - to.x).abs() <= px(1.0), "{kept:?} {to:?}");
    }
}
