//! The two opt-in dialog modes: the chord guard of a prompt and the edge handles of a resizable
//! dialog.

use std::time::Duration;

use gpui::{
    AnyElement, App, AppContext as _, Context, Empty, Entity, InteractiveElement as _, IntoElement,
    KeyDownEvent, Modifiers, ParentElement as _, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, Task, Window, div, px,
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
pub(super) struct Dragged {
    pub width: Option<f32>,
    pub height: Option<f32>,
}

impl Dragged {
    pub(super) fn keep(key: &SharedString, window: &mut Window, cx: &mut App) -> Entity<Self> {
        window.use_keyed_state(SharedString::from(format!("{key}:size")), cx, |_, _| {
            Self::default()
        })
    }

    /// Stores `size` for the axis of `edge`, within the bounds.
    pub(super) fn set(&mut self, edge: Edge, size: f32, window: &Window) {
        let viewport = window.viewport_size();
        let (slot, min, max) = match edge {
            Edge::Right => (
                &mut self.width,
                MIN_WIDTH,
                f32::from(viewport.width) * MAX_WIDTH_RATIO,
            ),
            Edge::Bottom => (
                &mut self.height,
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
    let state = state.clone();
    let el = div()
        .id(testid.clone())
        .absolute()
        .track_focus(&focus)
        .focus_ring()
        .on_drag(edge, |_, _, _, cx| cx.new(|_| Empty))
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
    mark(testid, el.rounded(px(lengths::S_1)).child(Empty))
        .focus(&focus)
        .widget(Widget {
            role: Some(Role::Splitter),
            label: Some(label),
            ..Widget::default()
        })
        .into_any_element()
}
