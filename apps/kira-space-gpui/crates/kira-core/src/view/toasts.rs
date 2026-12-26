//! Toasts: the queue, its expiry by the app's clock, and the host that draws the visible ones.

use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    App, Context, Entity, IntoElement, Render, SharedString, Subscription, Task, Window, WindowId,
};
use kira_i18n::messages::catalog::common;
use kira_ui::mark::mark;
use kira_ui::overlay::{self, ToastData, ToastKind, ToastQueue};

use crate::clock::Clock;
use crate::text::t;
use crate::view::corner::{Corner, CornerSlot};
use crate::view::overlays::OverlayRegistry;

type Action = Rc<dyn Fn(&mut App)>;

/// An error toast in `window`, for a caller with no queue of its own.
pub fn toast_error(window: WindowId, title: impl Into<SharedString>, cx: &mut App) {
    if let Some(overlays) = OverlayRegistry::of(window, cx) {
        let data = ToastData::new(ToastKind::Error, title);
        overlays.toasts.update(cx, |toasts, cx| {
            toasts.push(data, None, cx);
        });
    }
}

/// An error toast for a failure whose view is gone, in the focused window, else any.
pub fn toast_lost(message: impl Into<SharedString>, cx: &mut App) {
    let window = cx.active_window().or_else(|| cx.windows().first().copied());
    if let Some(window) = window {
        toast_error(window.window_id(), message, cx);
    }
}

/// The window's toasts. Time comes from [`Clock`], so a test moves it.
#[derive(Default)]
pub struct Toasts {
    queue: ToastQueue,
    actions: HashMap<u64, Action>,
    timer: Option<Task<()>>,
}

fn now_ms(cx: &App) -> u64 {
    u64::try_from(Clock::now(cx).as_millisecond()).unwrap_or_default()
}

impl Toasts {
    /// Shows `data`; `action` runs when its button is pressed. Returns the toast's id.
    pub fn push(&mut self, data: ToastData, action: Option<Action>, cx: &mut Context<Self>) -> u64 {
        let id = self.queue.push(data);
        match action {
            Some(action) => self.actions.insert(id, action),
            None => self.actions.remove(&id),
        };
        self.tick(cx);
        id
    }

    /// Ends a pending toast with its outcome; the outcome's time starts now.
    pub fn resolve(
        &mut self,
        id: u64,
        kind: ToastKind,
        title: impl Into<SharedString>,
        cx: &mut Context<Self>,
    ) {
        self.actions.remove(&id);
        self.queue.resolve(id, kind, title, now_ms(cx));
        self.tick(cx);
    }

    pub fn dismiss(&mut self, id: u64, cx: &mut Context<Self>) {
        if self.queue.dismiss(id) {
            self.actions.remove(&id);
            self.tick(cx);
        }
    }

    pub fn visible(&self) -> &[ToastData] {
        self.queue.visible()
    }

    fn take_action(&mut self, id: u64) -> Option<Action> {
        self.actions.get(&id).cloned()
    }

    /// Removes what is due and sleeps until the next deadline.
    fn tick(&mut self, cx: &mut Context<Self>) {
        for id in self.queue.expire(now_ms(cx)) {
            self.actions.remove(&id);
        }
        cx.notify();
        self.timer = self.queue.next_deadline().map(|deadline| {
            let wait = deadline.saturating_sub(now_ms(cx));
            cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(wait))
                    .await;
                this.update(cx, |toasts, cx| toasts.tick(cx)).ok();
            })
        });
    }
}

/// Draws the visible toasts in the corner.
pub struct ToastHost {
    toasts: Entity<Toasts>,
    corner: Entity<Corner>,
    _subscriptions: [Subscription; 2],
}

impl ToastHost {
    pub fn new(toasts: Entity<Toasts>, corner: Entity<Corner>, cx: &mut Context<Self>) -> Self {
        let subscriptions = [
            cx.observe(&toasts, |_, _, cx| cx.notify()),
            cx.observe(&corner, |_, _, cx| cx.notify()),
        ];
        Self {
            toasts,
            corner,
            _subscriptions: subscriptions,
        }
    }
}

impl Render for ToastHost {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let dismiss = t(cx, common::ACTION_DISMISS_LABEL, &[]);
        let shown: Vec<ToastData> = self.toasts.read(cx).visible().to_vec();
        if shown.is_empty() {
            return Corner::block(&self.corner, CornerSlot::Toasts, None, cx).into_any_element();
        }
        let toasts = shown.into_iter().map(|data| {
            let id = data.id;
            let (act, gone) = (self.toasts.clone(), self.toasts.clone());
            overlay::toast(&data, dismiss.clone())
                .on_action(move |_, cx| {
                    let action = act.update(cx, |toasts, cx| {
                        let action = toasts.take_action(id);
                        toasts.dismiss(id, cx);
                        action
                    });
                    // After the entity's update: the action may push a toast.
                    if let Some(action) = action {
                        action(cx);
                    }
                })
                .on_dismiss(move |_, cx| gone.update(cx, |toasts, cx| toasts.dismiss(id, cx)))
                .into_any_element()
        });
        let column = Corner::block(&self.corner, CornerSlot::Toasts, toasts, cx);
        mark("toaster", column)
            .data("sonner-toaster", "")
            .data("x-position", "right")
            .data("y-position", "top")
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use gpui::{AppContext as _, TestAppContext};

    use super::*;

    fn toasts(cx: &mut TestAppContext) -> Entity<Toasts> {
        cx.update(|cx| Clock::install_fixed(0, cx));
        cx.new(|_| Toasts::default())
    }

    fn titles(toasts: &Entity<Toasts>, cx: &TestAppContext) -> Vec<String> {
        toasts.read_with(cx, |t, _| {
            t.visible().iter().map(|d| d.title.to_string()).collect()
        })
    }

    #[gpui::test]
    fn a_toast_leaves_by_the_clock_and_a_pending_one_waits_for_its_outcome(
        cx: &mut TestAppContext,
    ) {
        let toasts = toasts(cx);
        let work = toasts.update(cx, |t, cx| {
            let data = ToastData::new(ToastKind::Info, "working").pending();
            t.push(data, None, cx)
        });
        toasts.update(cx, |t, cx| {
            let data = ToastData::new(ToastKind::Ok, "copied").ttl_ms(Some(1_000));
            t.push(data, None, cx);
        });
        cx.executor().advance_clock(Duration::from_millis(999));
        cx.run_until_parked();
        assert_eq!(titles(&toasts, cx), ["working", "copied"]);
        cx.executor().advance_clock(Duration::from_millis(1));
        cx.run_until_parked();
        assert_eq!(titles(&toasts, cx), ["working"]);

        cx.executor().advance_clock(Duration::from_secs(60));
        cx.run_until_parked();
        assert_eq!(titles(&toasts, cx), ["working"], "pending never expires");
        toasts.update(cx, |t, cx| t.resolve(work, ToastKind::Ok, "done", cx));
        cx.executor().advance_clock(Duration::from_millis(4_999));
        cx.run_until_parked();
        assert_eq!(titles(&toasts, cx), ["done"]);
        cx.executor().advance_clock(Duration::from_millis(1));
        cx.run_until_parked();
        assert!(titles(&toasts, cx).is_empty());
    }

    #[gpui::test]
    fn sticky_toasts_never_hold_back_a_newer_one(cx: &mut TestAppContext) {
        let toasts = toasts(cx);
        toasts.update(cx, |t, cx| {
            for (name, ttl) in [("a", None), ("b", None), ("c", None), ("d", Some(1_000))] {
                let data = ToastData::new(ToastKind::Info, name).ttl_ms(ttl);
                t.push(data, None, cx);
            }
        });
        assert_eq!(titles(&toasts, cx), ["b", "c", "d"]);
        cx.executor().advance_clock(Duration::from_millis(1_000));
        cx.run_until_parked();
        assert_eq!(titles(&toasts, cx), ["a", "b", "c"]);
    }
}
