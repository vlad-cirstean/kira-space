//! Toasts: a card with a title, an optional description, a pending spinner and an optional action,
//! and the queue that decides which are shown and when each leaves.
//!
//! `gpui-component`'s notification list owns its timers and cannot mark a card, hold a pending
//! toast or show a bounded queue. The queue here is plain data stepped by the host's clock: the
//! host passes `now` in milliseconds, so a test steps time exactly.

use std::rc::Rc;

use gpui::{
    App, IntoElement, ParentElement as _, RenderOnce, Role, SharedString, Styled as _, Window, div,
    px,
};

use crate::controls::{ButtonVariant, focus_for};
use crate::icon::icon;
use crate::mark::{Widget, mark, text};
use crate::overlay::Callback;
use crate::overlay::parts::{Action, action_button, close_button};
use crate::overlay::surface::Surface as _;
use crate::style::{KiraStyle as _, TextSize};
use crate::tokens::{colours, lengths};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ToastKind {
    Info,
    Ok,
    Warn,
    Error,
}

impl ToastKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Info => "info",
            Self::Ok => "ok",
            Self::Warn => "warn",
            Self::Error => "error",
        }
    }
}

#[derive(Clone, Debug)]
pub struct ToastData {
    pub id: u64,
    /// A toast pushed with a key replaces the queued one of the same key.
    pub key: Option<SharedString>,
    pub kind: ToastKind,
    pub title: SharedString,
    pub description: Option<SharedString>,
    /// Work in progress: a spinner, no expiry, until `resolve`.
    pub pending: bool,
    /// The action button label.
    pub action: Option<SharedString>,
    /// Shown time before it leaves; `None` stays until dismissed.
    pub ttl_ms: Option<u64>,
    shown_at: Option<u64>,
}

impl ToastData {
    pub fn new(kind: ToastKind, title: impl Into<SharedString>) -> Self {
        Self {
            id: 0,
            key: None,
            kind,
            title: title.into(),
            description: None,
            pending: false,
            action: None,
            ttl_ms: Some(DEFAULT_TTL_MS),
            shown_at: None,
        }
    }

    #[must_use]
    pub fn key(mut self, key: impl Into<SharedString>) -> Self {
        self.key = Some(key.into());
        self
    }

    #[must_use]
    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    #[must_use]
    pub fn pending(mut self) -> Self {
        self.pending = true;
        self
    }

    #[must_use]
    pub fn action(mut self, label: impl Into<SharedString>) -> Self {
        self.action = Some(label.into());
        self
    }

    #[must_use]
    pub fn ttl_ms(mut self, ttl: Option<u64>) -> Self {
        self.ttl_ms = ttl;
        self
    }
}

pub const DEFAULT_TTL_MS: u64 = 5_000;
pub const MAX_VISIBLE: usize = 3;

/// Toasts in arrival order. The first `MAX_VISIBLE` show; the rest wait and start their time when
/// they show.
#[derive(Default)]
pub struct ToastQueue {
    next: u64,
    items: Vec<ToastData>,
}

impl ToastQueue {
    /// Adds a toast, or replaces the one with the same key in place. Returns its id.
    pub fn push(&mut self, mut data: ToastData) -> u64 {
        if let Some(key) = &data.key
            && let Some(old) = self.items.iter_mut().find(|t| t.key.as_ref() == Some(key))
        {
            data.id = old.id;
            *old = data;
            return old.id;
        }
        self.next += 1;
        data.id = self.next;
        let id = data.id;
        self.items.push(data);
        id
    }

    /// Ends a pending toast with its outcome; the outcome's time starts now.
    pub fn resolve(&mut self, id: u64, kind: ToastKind, title: impl Into<SharedString>, now: u64) {
        if let Some(toast) = self.items.iter_mut().find(|t| t.id == id) {
            toast.pending = false;
            toast.kind = kind;
            toast.title = title.into();
            toast.description = None;
            toast.action = None;
            toast.shown_at = Some(now);
            toast.ttl_ms.get_or_insert(DEFAULT_TTL_MS);
        }
    }

    pub fn dismiss(&mut self, id: u64) -> bool {
        let before = self.items.len();
        self.items.retain(|t| t.id != id);
        self.items.len() != before
    }

    pub fn visible(&self) -> &[ToastData] {
        &self.items[..self.items.len().min(MAX_VISIBLE)]
    }

    pub fn waiting(&self) -> usize {
        self.items.len().saturating_sub(MAX_VISIBLE)
    }

    /// Starts the time of toasts that just showed and removes the ones whose time is up. A removal
    /// shows the next waiting toast, which starts at `now`. Returns the removed ids.
    pub fn expire(&mut self, now: u64) -> Vec<u64> {
        let mut gone = Vec::new();
        loop {
            let mut removed = None;
            for (at, toast) in self.items.iter_mut().take(MAX_VISIBLE).enumerate() {
                let shown = *toast.shown_at.get_or_insert(now);
                if let Some(ttl) = toast.ttl_ms
                    && !toast.pending
                    && now.saturating_sub(shown) >= ttl
                {
                    removed = Some(at);
                    break;
                }
            }
            let Some(at) = removed else { break };
            gone.push(self.items.remove(at).id);
        }
        gone
    }

    /// When `expire` next has work, for the host's timer.
    pub fn next_deadline(&self) -> Option<u64> {
        self.visible()
            .iter()
            .filter(|t| !t.pending)
            .filter_map(|t| Some(t.shown_at? + t.ttl_ms?))
            .min()
    }
}

#[derive(IntoElement)]
pub struct Toast {
    data: ToastData,
    dismiss_label: SharedString,
    on_action: Option<Callback>,
    on_dismiss: Option<Callback>,
}

pub fn toast(data: &ToastData, dismiss_label: impl Into<SharedString>) -> Toast {
    Toast {
        data: data.clone(),
        dismiss_label: dismiss_label.into(),
        on_action: None,
        on_dismiss: None,
    }
}

impl Toast {
    #[must_use]
    pub fn on_action(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_action = Some(Rc::new(f));
        self
    }

    #[must_use]
    pub fn on_dismiss(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_dismiss = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for Toast {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let ToastData {
            id,
            kind,
            title,
            description,
            pending,
            action,
            ..
        } = self.data;
        let tone = match kind {
            ToastKind::Info => colours::FG_MUTED,
            ToastKind::Ok => colours::OK,
            ToastKind::Warn => colours::WARN,
            ToastKind::Error => colours::ERROR,
        };
        let glyph = if pending {
            icon("loader").spinning(true).into_any_element()
        } else {
            icon(match kind {
                ToastKind::Info => "info",
                ToastKind::Ok => "check",
                ToastKind::Warn => "warning",
                ToastKind::Error => "error",
            })
            .into_any_element()
        };
        let dismiss_focus = focus_for(
            &SharedString::from(format!("toast-{id}:dismiss")),
            window,
            cx,
        );
        let body = div()
            .flex()
            .items_center()
            .gap(px(lengths::S_2))
            .p(px(lengths::S_3))
            .floating_surface()
            .text_scale(TextSize::Md)
            .child(div().flex_none().text_color(tone.hsla()).child(glyph))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .child(mark("toast-title", div().child(text(title.clone()))))
                    .children(description.map(|d| {
                        mark(
                            "toast-description",
                            div()
                                .text_scale(TextSize::Sm)
                                .text_color(colours::FG_MUTED.hsla())
                                .child(text(d)),
                        )
                    })),
            )
            .children(action.map(|label| {
                action_button(Action {
                    testid: "toast-action".into(),
                    label,
                    variant: ButtonVariant::DialogPrimary,
                    pending: false,
                    disabled: false,
                    focus_key: Some(format!("toast-{id}:action").into()),
                    on_click: self.on_action,
                })
            }))
            .child(close_button(
                "toast-dismiss".into(),
                self.dismiss_label,
                &dismiss_focus,
                self.on_dismiss.unwrap_or_else(|| Rc::new(|_, _| {})),
            ));
        mark("toast", body)
            .variant(kind.name())
            .flag("pending", pending)
            .widget(Widget {
                role: Some(Role::Status),
                label: Some(title),
                ..Widget::default()
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data(title: &str) -> ToastData {
        ToastData::new(ToastKind::Info, title.to_owned()).ttl_ms(Some(1_000))
    }

    #[test]
    fn only_three_show_and_a_waiting_toast_starts_when_one_leaves() {
        let mut queue = ToastQueue::default();
        for name in ["a", "b", "c", "d"] {
            queue.push(data(name));
        }
        assert!(queue.expire(0).is_empty());
        assert_eq!(queue.visible().len(), 3);
        assert_eq!(queue.waiting(), 1);
        // a, b and c leave together; d shows at 1000 and runs to 2000.
        assert_eq!(queue.expire(1_000), vec![1, 2, 3]);
        assert_eq!(queue.visible()[0].title, "d");
        assert_eq!(queue.next_deadline(), Some(2_000));
        assert!(queue.expire(1_999).is_empty());
        assert_eq!(queue.expire(2_000), vec![4]);
    }

    #[test]
    fn a_pending_toast_stays_until_resolved_and_resolving_restarts_its_time() {
        let mut queue = ToastQueue::default();
        let id = queue.push(data("working").pending());
        queue.expire(0);
        assert!(queue.expire(60_000).is_empty());
        assert_eq!(queue.next_deadline(), None);
        queue.resolve(id, ToastKind::Ok, "done", 60_000);
        assert!(queue.expire(60_999).is_empty());
        assert_eq!(queue.expire(61_000), vec![id]);
    }

    #[test]
    fn a_keyed_toast_replaces_in_place() {
        let mut queue = ToastQueue::default();
        let first = queue.push(data("copy").key("copy"));
        let other = queue.push(data("other"));
        let again = queue.push(data("copy again").key("copy"));
        assert_eq!(first, again);
        assert_eq!(queue.visible()[0].title, "copy again");
        assert_eq!(queue.visible()[1].id, other);
        assert!(queue.dismiss(other));
        assert!(!queue.dismiss(other));
    }
}
