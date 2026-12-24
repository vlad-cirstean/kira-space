//! The quick-capture popup: Enter adds the clipboard text to Later, the submit chord to Today, and
//! Escape or losing focus closes it.

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, IntoElement, Keystroke, ParentElement as _,
    Render, Role, Styled as _, Subscription, Task, Window, div, px,
};
use gpui_component::input::InputState;
use kira_core::behaviour::action::AsyncAction;
use kira_core::clock::Clock;
use kira_core::shortcuts::{ShortcutId, chord, is_mac};
use kira_core::slices::SliceWindow;
use kira_core::text::t;
use kira_i18n::messages::catalog::{common, space};
use kira_query::client;
use kira_query::hub;
use kira_ui::controls::{
    AlertVariant, ButtonSize, ButtonVariant, InlineKind, action_button, alert, badge, inline_state,
    kbd,
};
use kira_ui::forms::form_input;
use kira_ui::mark::{mark, text};
use kira_ui::tokens::{colours, lengths};
use kira_wire::bridge::{
    CAPTURE_SERVICE_CONFIRM, CAPTURE_SERVICE_DISMISS, CAPTURE_SERVICE_READY,
    CAPTURE_SERVICE_WINDOW_ITEM, CaptureConfirmArgs, CaptureItem, CaptureWindowArgs,
};
use kira_wire::channels::CAPTURE_ITEM;

pub(crate) struct CaptureWindow {
    window_key: String,
    item: Option<CaptureItem>,
    title: Entity<InputState>,
    /// Set when a new item needs the title filled, focused and selected.
    fill: bool,
    notice: String,
    confirm: AsyncAction,
    /// Whether the panel had focus; one that never had it stays.
    focused: bool,
    _load: Task<()>,
    _subscriptions: Vec<Subscription>,
}

fn today(cx: &App) -> String {
    let date = Clock::zone(cx).to_datetime(Clock::now(cx)).date();
    format!("{}-{:02}-{:02}", date.year(), date.month(), date.day())
}

impl CaptureWindow {
    pub(crate) fn new(win: &SliceWindow, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let window_key = win.key.clone();
        let title = cx.new(|cx| InputState::new(window, cx));
        let args = CaptureWindowArgs {
            window_key: window_key.clone(),
        };
        let first = client::call(CAPTURE_SERVICE_WINDOW_ITEM, (args.clone(),), cx);
        let load = cx.spawn(async move |this, cx| {
            let Ok(item) = first.wait().await else {
                return;
            };
            this.update(cx, |this, cx| {
                if this.item.is_none()
                    && let Some(item) = item
                {
                    this.show(item, cx);
                }
                let ready = client::call(CAPTURE_SERVICE_READY, (args,), cx);
                kira_core::log::fire(ready, "capture", "cannot focus the capture panel", cx);
            })
            .ok();
        });
        let me = cx.weak_entity();
        let key = window_key.clone();
        // A second hotkey press pushes its item here and replaces the content.
        let pushed = hub::subscribe(CAPTURE_ITEM, cx, move |push, cx| {
            if push.window.as_deref().is_some_and(|window| window != key) {
                return;
            }
            if let Ok(item) = push.payload {
                me.update(cx, |this, cx| this.show(item, cx)).ok();
            }
        });
        let (me, home) = (cx.weak_entity(), window.window_handle());
        // Before key bindings: the title field would take Enter and Escape.
        let keys = cx.intercept_keystrokes(move |event, window, cx| {
            if window.window_handle() != home {
                return;
            }
            me.update(cx, |this, cx| {
                if this.key(&event.keystroke, window, cx) {
                    cx.stop_propagation();
                }
            })
            .ok();
        });
        let activation = cx.observe_window_activation(window, |this, window, cx| {
            if window.is_window_active() {
                this.focused = true;
            } else if this.focused && !this.confirm.pending() {
                this.focused = false;
                this.close(cx);
            }
        });
        Self {
            window_key,
            item: None,
            title,
            fill: false,
            notice: String::new(),
            confirm: AsyncAction::default(),
            focused: window.is_window_active(),
            _load: load,
            _subscriptions: vec![pushed, keys, activation],
        }
    }

    fn show(&mut self, item: CaptureItem, cx: &mut Context<Self>) {
        self.item = Some(item);
        self.fill = true;
        self.notice.clear();
        self.confirm.reset();
        cx.notify();
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        let args = CaptureWindowArgs {
            window_key: self.window_key.clone(),
        };
        let call = client::call(CAPTURE_SERVICE_DISMISS, (args,), cx);
        kira_core::log::fire(call, "capture", "cannot close the capture panel", cx);
    }

    fn is_empty(&self) -> bool {
        self.item.as_ref().is_some_and(|item| item.kind == "empty")
    }

    fn key(&mut self, key: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        // The title is the panel's one field: Tab leaves it.
        if key.key == "tab" {
            window.blur(cx);
            return true;
        }
        let enter = key.key == "enter";
        if key.key == "escape" {
            self.close(cx);
            return true;
        }
        if !enter {
            return false;
        }
        let held = key.modifiers;
        let submit = if is_mac(cx) {
            held.platform
        } else {
            held.control
        };
        if self.is_empty() || !self.notice.is_empty() {
            self.close(cx);
        } else if submit {
            let day = today(cx);
            self.add(Some(day), cx);
        } else if !held.shift && !held.alt {
            self.add(None, cx);
        }
        true
    }

    fn add(&mut self, day: Option<String>, cx: &mut Context<Self>) {
        let Some(item) = self.item.as_ref() else {
            return;
        };
        if self.confirm.pending() {
            return;
        }
        let args = CaptureConfirmArgs {
            window_key: self.window_key.clone(),
            item_id: item.id.clone(),
            title: self.title.read(cx).value().to_string(),
            day,
        };
        let call = client::call(CAPTURE_SERVICE_CONFIRM, (args,), cx);
        self.confirm.run(
            cx,
            |this| &mut this.confirm,
            move |_| call.wait(),
            |result, this, _| this.notice = result.notice,
        );
        cx.notify();
    }

    fn hint(chord: impl Into<kira_ui::controls::Chord>, label: String) -> gpui::Div {
        div()
            .flex()
            .items_center()
            .gap(px(lengths::S_1))
            .child(kbd(chord))
            .child(text(label))
    }

    fn muted(value: String) -> gpui::Div {
        div()
            .text_color(colours::FG_MUTED.hsla())
            .child(text(value))
    }

    fn empty(&self, cx: &mut Context<Self>) -> AnyElement {
        let me = cx.weak_entity();
        let dismiss = action_button("capture-dismiss")
            .label(t(cx, common::ACTION_DISMISS_LABEL, &[]))
            .variant(ButtonVariant::Dialog)
            .size(ButtonSize::KiraLg)
            .on_press(move |_, cx| {
                me.update(cx, |this, cx| this.close(cx)).ok();
            });
        div()
            .flex()
            .flex_col()
            .size_full()
            .child(mark(
                "capture-empty",
                inline_state(InlineKind::Empty).child(text(t(cx, space::CAPTURE_EMPTY_BODY, &[]))),
            ))
            .child(div().flex_1())
            .child(div().flex().justify_end().child(dismiss))
            .into_any_element()
    }

    fn form(&self, item: &CaptureItem, cx: &mut Context<Self>) -> AnyElement {
        let pending = self.confirm.pending();
        let change_request = item.kind == "changeRequest";
        let mut body = div().flex().flex_col().size_full().gap(px(lengths::S_2));
        if !item.label.is_empty() {
            body = body.child(div().flex().child(mark(
                "capture-label",
                div().child(badge("capture-label-badge").child(text(item.label.clone()))),
            )));
        }
        body = body.child(mark(
            "capture-text",
            div()
                .max_h(px(112.0))
                .overflow_hidden()
                .child(text(item.text.clone())),
        ));
        if item.truncated {
            body = body.child(mark(
                "capture-truncated",
                Self::muted(t(cx, space::CAPTURE_TRUNCATED_BODY, &[])),
            ));
        }
        body = body.child(form_input("capture-title", &self.title).disabled(pending));
        if change_request && pending {
            body = body.child(mark(
                "capture-pending",
                Self::muted(t(cx, space::CAPTURE_FETCHING_BODY, &[])),
            ));
        } else if change_request && self.notice.is_empty() {
            body = body.child(mark(
                "capture-review",
                Self::muted(t(cx, space::CAPTURE_REVIEW_BODY, &[])),
            ));
        }
        if let Some(error) = self.confirm.error() {
            body = body.child(mark(
                "capture-error",
                alert(AlertVariant::Error).child(text(error.to_owned())),
            ));
        }
        if !self.notice.is_empty() {
            body = body.child(mark(
                "capture-notice",
                alert(AlertVariant::Warn).child(text(self.notice.clone())),
            ));
        }
        let enter = || t(cx, common::KEY_ENTER_LABEL, &[]);
        let close = t(cx, common::ACTION_CLOSE_LABEL, &[]);
        let mut hints = div()
            .flex()
            .justify_end()
            .gap(px(lengths::S_3))
            .text_color(colours::FG_MUTED.hsla());
        if self.notice.is_empty() {
            hints = hints
                .child(mark(
                    "capture-hint-later",
                    Self::hint(enter(), t(cx, common::LATER_LABEL, &[])),
                ))
                .child(mark(
                    "capture-hint-today",
                    Self::hint(
                        chord(ShortcutId::FormSubmit, cx),
                        t(cx, space::COMMON_DAY_TODAY_LABEL, &[]),
                    ),
                ))
                .child(Self::hint(t(cx, common::KEY_ESCAPE_LABEL, &[]), close));
        } else {
            hints = hints
                .child(Self::hint(enter(), close.clone()))
                .child(Self::hint(t(cx, common::KEY_ESCAPE_LABEL, &[]), close));
        }
        body.child(div().flex_1()).child(hints).into_any_element()
    }
}

impl Render for CaptureWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if std::mem::take(&mut self.fill)
            && let Some(item) = &self.item
        {
            let value = item.title.clone();
            self.title.update(cx, |input, cx| {
                input.set_value(value, window, cx);
                input.focus(window, cx);
                input.select_all(window, cx);
            });
        }
        let content = match &self.item {
            None => div().into_any_element(),
            Some(_) if self.is_empty() => self.empty(cx),
            Some(item) => {
                let item = item.clone();
                self.form(&item, cx)
            }
        };
        let label = t(cx, space::CAPTURE_WINDOW_LABEL, &[]);
        mark(
            "capture-window",
            div()
                .flex()
                .flex_col()
                .size_full()
                .p(px(lengths::S_3))
                .bg(colours::BG_CHROME.hsla())
                .text_color(colours::FG.hsla())
                .child(content),
        )
        .role(Role::Group, &label)
    }
}
