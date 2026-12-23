//! The loading motion, and the delay that keeps a fast load from flashing one.

use std::time::Duration;

use gpui::{App, Context, ElementId, IntoElement, Role, SharedString, Task, Window};

use crate::icon::icon;
use crate::mark::{Widget, mark};

/// How long a loading placeholder waits before it shows (`SPINNER_DELAY` of the web theme).
pub const SPINNER_DELAY: Duration = Duration::from_millis(300);

/// The glyph a spinner turns.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum SpinnerIcon {
    #[default]
    Loading,
    Sync,
    Refresh,
}

impl SpinnerIcon {
    fn name(self) -> &'static str {
        match self {
            Self::Loading => "loading",
            Self::Sync => "sync",
            Self::Refresh => "refresh",
        }
    }
}

/// A turning icon. `label` names it (`status`); `None` leaves it decorative.
/// `size` is 12, 13 or 24.
pub fn spinner(size: f32, glyph: SpinnerIcon, label: Option<SharedString>) -> impl IntoElement {
    mark("spinner", icon(glyph.name()).size(size).spinning(true)).widget(Widget {
        role: label.is_some().then_some(Role::Status),
        label,
        ..Widget::default()
    })
}

/// Whether a placeholder is due: true once `active` held for `SPINNER_DELAY`.
#[derive(Default)]
struct Due {
    shown: bool,
    waiting: Option<Task<()>>,
}

impl Due {
    fn track(&mut self, active: bool, cx: &mut Context<Self>) {
        if !active {
            self.shown = false;
            self.waiting = None;
        } else if !self.shown && self.waiting.is_none() {
            self.waiting = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(SPINNER_DELAY).await;
                this.update(cx, |due, cx| {
                    due.shown = true;
                    due.waiting = None;
                    cx.notify();
                })
                .ok();
            }));
        }
    }
}

/// True once `active` has held for `SPINNER_DELAY`; `id` keeps the timer across frames.
pub fn delayed(id: impl Into<ElementId>, active: bool, window: &mut Window, cx: &mut App) -> bool {
    let due = window.use_keyed_state(id, cx, |_, _| Due::default());
    due.update(cx, |due, cx| due.track(active, cx));
    due.read(cx).shown
}
