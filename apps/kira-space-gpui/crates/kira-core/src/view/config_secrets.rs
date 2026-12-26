//! The credentials a config file references: entered once, never shown, cleared on close.

use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;

use gpui::{
    App, AppContext as _, Context, Div, Entity, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Subscription, WeakEntity, Window, div, px,
};
use gpui_component::input::{InputEvent, InputState};
use kira_backend::CallError;
use kira_i18n::messages::catalog::common;
use kira_query::error::error_text;
use kira_ui::controls::{
    ActionButton, AlertVariant, BadgeVariant, ButtonSize, ButtonVariant, Tone as ButtonTone,
    action_button, alert, badge, data_text, error_alert, sized_of, subtle,
};
use kira_ui::forms::field;
use kira_ui::forms::{secret_input, section_heading};
use kira_ui::mark::{mark, text};
use kira_ui::overlay::{Dialog, DialogSize};
use kira_ui::style::TextSize;
use kira_ui::tokens::lengths;

use crate::behaviour::action::{AsyncAction, held};
use crate::dialogs::confirm::{Question, Tone};
use crate::text::t;
use crate::view::confirm::ask_view;
use crate::view::dialog_host::{framed, guarded, submit_footer_without_chip, submits};
use crate::view::layers::{HostLayers, LayerSlot};
use crate::view::toasts::toast_lost;
use crate::work::git_credential::Secret;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SecretRow {
    pub name: String,
    pub set: bool,
    pub referenced: bool,
}

/// What the owner's view of the file says about its secrets.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SecretList {
    pub rows: Vec<SecretRow>,
    /// Whether the machine can keep a secret; `reason` says why not.
    pub available: bool,
    pub reason: Option<String>,
}

/// One write the section asks of its owner.
pub enum SecretChange {
    Set { name: String, value: Secret },
    Delete { name: String },
}

/// Sends a change and puts the view it answers where the owner reads it.
pub type SecretWrite =
    Rc<dyn Fn(SecretChange, &mut App) -> Pin<Box<dyn Future<Output = Result<(), CallError>>>>>;

/// Section `<prefix>s`, rows `<prefix>-<name>`.
pub struct ConfigSecrets {
    prefix: &'static str,
    title: Option<SharedString>,
    hint: SharedString,
    list: SecretList,
    write: SecretWrite,
    /// The secret whose value is being typed.
    target: Option<String>,
    value: Entity<InputState>,
    visible: bool,
    action: AsyncAction,
    /// Closing a typed value asks first.
    guard: bool,
    /// The value dialog's place among the overlays: without one it and a confirm over it take
    /// the focus from each other without end.
    slot: LayerSlot,
    layers: HostLayers,
    _subscription: Subscription,
}

impl ConfigSecrets {
    pub fn new(
        prefix: &'static str,
        hint: impl Into<SharedString>,
        write: SecretWrite,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (value, subscription) = secret_value_input(Self::submit, window, cx);
        cx.on_release_in(window, |this, window, cx| {
            this.layers.sync(&mut this.slot, false, window, cx);
        })
        .detach();
        Self {
            prefix,
            title: None,
            hint: hint.into(),
            list: SecretList::default(),
            write,
            target: None,
            value,
            visible: false,
            action: AsyncAction::default(),
            guard: false,
            slot: LayerSlot::default(),
            layers: HostLayers::of(window, cx),
            _subscription: subscription,
        }
    }

    /// The section's heading, where it is not the stock one.
    #[must_use]
    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into());
        self
    }

    #[must_use]
    pub fn guard_discard(mut self) -> Self {
        self.guard = true;
        self
    }

    pub fn show(&mut self, list: SecretList, cx: &mut Context<Self>) {
        if self.list != list {
            self.list = list;
            cx.notify();
        }
    }

    /// Whether the value dialog is open.
    pub fn typing(&self) -> bool {
        self.target.is_some()
    }

    fn open(&mut self, name: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        self.target = name;
        self.visible = false;
        // Never under another secret: an older write is left to run and only logged.
        self.action.abort();
        self.action.reset();
        self.value.update(cx, |state, cx| {
            state.set_value("", window, cx);
            state.set_masked(true, window, cx);
        });
        let shown = self.target.is_some();
        self.layers.sync(&mut self.slot, shown, window, cx);
        cx.notify();
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let value = Secret::from(self.value.read(cx).value().to_string());
        let ready = !value.is_empty() && !self.action.pending();
        let Some(name) = self.target.clone().filter(|_| ready) else {
            return;
        };
        let write = self.write.clone();
        let window = window.window_handle();
        self.action.run(
            cx,
            |this| &mut this.action,
            move |cx| {
                let sent = write(SecretChange::Set { name, value }, cx);
                held(cx, sent, |_, _| {})
            },
            move |(), _, cx| {
                let view = cx.weak_entity();
                cx.defer(move |cx| {
                    window
                        .update(cx, |_, window, cx| {
                            view.update(cx, |this, cx| this.open(None, window, cx)).ok();
                        })
                        .ok();
                });
            },
        );
    }

    fn ask_delete(&mut self, name: String, window: &mut Window, cx: &mut Context<Self>) {
        let question = Question::delete(
            t(
                cx,
                common::CONFIG_SECRETS_DELETE_CONFIRM_TITLE,
                &[("name", name.clone().into())],
            ),
            t(cx, common::CONFIG_SECRETS_DELETE_CONFIRM_BODY, &[]),
            cx,
        );
        ask_view(question, window, cx, move |this, _, cx| {
            let write = this.write.clone();
            this.action.run(
                cx,
                |this| &mut this.action,
                move |cx| {
                    let sent = write(SecretChange::Delete { name }, cx);
                    held(cx, sent, |_, _| {})
                },
                |(), _, _| {},
            );
        });
    }

    fn row(&self, row: &SecretRow, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let prefix = self.prefix;
        let SecretRow {
            name,
            set,
            referenced,
        } = row.clone();
        let status = match set {
            true => (BadgeVariant::Ok, common::CONFIG_SECRETS_SET_STATUS),
            false => (BadgeVariant::Warn, common::UNSET_STATUS),
        };
        let unused = (!referenced).then(|| {
            badge(format!("{prefix}-unused")).label(t(
                cx,
                common::CONFIG_SECRETS_UNUSED_STATUS,
                &[],
            ))
        });
        let view = cx.entity();
        let (edit, remove) = (name.clone(), name.clone());
        let change = secret_set_button(format!("{prefix}-set"), cx)
            .disabled(!self.list.available)
            .on_press({
                let view = view.clone();
                move |window, cx| {
                    view.update(cx, |this, cx| this.open(Some(edit.clone()), window, cx));
                }
            });
        let delete = set.then(|| {
            secret_delete_button(format!("{prefix}-delete"), cx).on_press(move |window, cx| {
                view.update(cx, |this, cx| this.ask_delete(remove.clone(), window, cx));
            })
        });
        let body = div()
            .flex()
            .items_center()
            .gap(px(lengths::S_4))
            .child(
                sized_of(TextSize::Sm, data_text(name.clone()).truncate())
                    .flex_1()
                    .min_w_0(),
            )
            .children(unused)
            .child(
                badge(format!("{prefix}-state"))
                    .variant(status.0)
                    .label(t(cx, status.1, &[])),
            )
            .child(change)
            .children(delete);
        mark(format!("{prefix}-{name}"), body)
    }

    fn entry(&self, name: &str, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let view = SecretEntry {
            prefix: self.prefix,
            name,
            input: &self.value,
            visible: self.visible,
            error: self.action.error(),
            blocked: false,
            pending: self.action.pending(),
        }
        .dialog(
            |this| &mut this.visible,
            |this, window, cx| this.open(None, window, cx),
            Self::submit,
            cx,
        )
        .top(self.layers.is_top(&self.slot, cx));
        let view = if self.guard {
            let dirty = !self.value.read(cx).value().is_empty();
            guarded(
                view.dirty(dirty),
                |this, window, cx| this.open(None, window, cx),
                cx,
            )
        } else {
            view
        };
        submits(view, Self::submit, cx)
    }
}

/// Sends typed secrets with a file's save: `work` runs to its end whoever still waits, `landed`
/// runs on success, and a failure after `dialog` closed is a toast under `name`.
pub fn send_typed<D: 'static, W: Future<Output = Result<(), CallError>> + 'static>(
    work: W,
    dialog: WeakEntity<D>,
    name: String,
    landed: fn(&mut App),
    cx: &App,
) -> impl Future<Output = Result<(), CallError>> + use<D, W> {
    held(cx, work, move |result, cx| match result {
        Ok(()) => landed(cx),
        Err(error) if dialog.upgrade().is_none() => {
            toast_lost(format!("{name}: {}", error_text(error)), cx);
        }
        Err(_) => {}
    })
}

/// The row button that opens the value dialog.
pub fn secret_set_button(id: impl Into<SharedString>, cx: &App) -> ActionButton {
    action_button(id.into())
        .icon("edit")
        .label(t(cx, common::CONFIG_SECRETS_SET_LABEL, &[]))
        .variant(ButtonVariant::Toolbar)
        .size(ButtonSize::Kira)
}

pub fn secret_delete_button(id: impl Into<SharedString>, cx: &App) -> ActionButton {
    action_button(id.into())
        .icon("trash")
        .label(t(cx, common::ACTION_DELETE_LABEL, &[]))
        .tone(ButtonTone::Error)
        .variant(ButtonVariant::Toolbar)
        .size(ButtonSize::Kira)
}

/// Why no secret can be kept on this machine; an empty or missing `reason` gets the stock line.
pub fn storage_off(testid: impl Into<SharedString>, reason: Option<String>, cx: &App) -> Div {
    let reason = reason
        .filter(|r| !r.is_empty())
        .unwrap_or_else(|| t(cx, common::CONFIG_SECRETS_STORAGE_OFF_HINT, &[]));
    div().child(mark(
        testid.into(),
        alert(AlertVariant::Warn).child(text(reason)),
    ))
}

/// A masked one-line input for a credential; Enter runs `submit`, typing redraws the owner.
pub fn secret_value_input<V: 'static>(
    submit: fn(&mut V, &mut Window, &mut Context<V>),
    window: &mut Window,
    cx: &mut Context<V>,
) -> (Entity<InputState>, Subscription) {
    let value = cx.new(|cx| InputState::new(window, cx));
    value.update(cx, |state, cx| state.set_masked(true, window, cx));
    let subscription = cx.subscribe_in(
        &value,
        window,
        move |this, _, event, window, cx| match event {
            InputEvent::PressEnter { .. } => submit(this, window, cx),
            InputEvent::Change => cx.notify(),
            InputEvent::Focus | InputEvent::Blur => {}
        },
    );
    (value, subscription)
}

/// The dialog a credential is typed in: `<prefix>-dialog`, `-value`, `-close`, `-save`.
pub struct SecretEntry<'a> {
    pub prefix: &'a str,
    pub name: &'a str,
    pub input: &'a Entity<InputState>,
    pub visible: bool,
    pub error: Option<&'a str>,
    /// Save stays off, besides for an empty value.
    pub blocked: bool,
    pub pending: bool,
}

impl SecretEntry<'_> {
    /// `visible` is the owner's flag the eye toggles. The caller wraps the dialog in `submits`.
    pub fn dialog<V: 'static>(
        self,
        visible: fn(&mut V) -> &mut bool,
        close: fn(&mut V, &mut Window, &mut Context<V>),
        save: fn(&mut V, &mut Window, &mut Context<V>),
        cx: &Context<V>,
    ) -> Dialog {
        let view = cx.entity();
        let (closes, toggles) = (view.clone(), view);
        let prefix = self.prefix;
        let input = secret_input(
            format!("{prefix}-value"),
            self.input,
            t(cx, common::SECRET_SHOW_LABEL, &[]),
        )
        .visible(self.visible)
        .on_toggle(move |_, cx| {
            toggles.update(cx, |this, cx| {
                let shown = visible(this);
                *shown = !*shown;
                cx.notify();
            });
        });
        let value = field(t(cx, common::FIELD_VALUE_LABEL, &[])).child(input);
        let title = t(
            cx,
            common::CONFIG_SECRETS_DIALOG_TITLE,
            &[("name", self.name.to_owned().into())],
        );
        let hint = subtle(t(cx, common::CONFIG_SECRETS_DIALOG_HINT, &[]));
        let mut surface = framed(format!("{prefix}-dialog"), title, cx)
            .close_testid(format!("{prefix}-close"))
            .size(DialogSize::Sm)
            .on_close(move |window, cx| closes.update(cx, |this, cx| close(this, window, cx)))
            .body(value)
            .body(hint);
        for words in error_alert("alert", self.error.map(str::to_owned)) {
            surface = surface.body(words);
        }
        submit_footer_without_chip(
            surface,
            (
                format!("{prefix}-save"),
                t(cx, common::ACTION_SAVE_LABEL, &[]),
                Tone::Primary,
            ),
            !self.blocked && !self.input.read(cx).value().is_empty(),
            self.pending,
            save,
            cx,
        )
    }
}

impl Render for ConfigSecrets {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let prefix = self.prefix;
        let title = self
            .title
            .clone()
            .unwrap_or_else(|| t(cx, common::CONFIG_SECRETS_TITLE, &[]).into());
        let mut section = div()
            .flex()
            .flex_col()
            .min_w_0()
            .gap(px(lengths::S_4))
            .child(section_heading(title).flush())
            .child(subtle(self.hint.clone()));
        if !self.list.available {
            section = section.child(storage_off(
                format!("{prefix}s-storage-off"),
                self.list.reason.clone(),
                cx,
            ));
        }
        if self.list.rows.is_empty() {
            section = section.child(mark(
                format!("{prefix}s-none"),
                subtle(t(cx, common::CONFIG_SECRETS_NONE_HINT, &[])),
            ));
        }
        if !self.list.rows.is_empty() {
            let mut rows = div().flex().flex_col().gap(px(lengths::S_2));
            for row in self.list.rows.clone() {
                rows = rows.child(self.row(&row, cx));
            }
            section = section.child(rows);
        }
        let error = self.action.error().filter(|_| self.target.is_none());
        section = section.children(error_alert(
            format!("{prefix}-error"),
            error.map(str::to_owned),
        ));
        if let Some(name) = self.target.clone() {
            section = section.child(self.entry(&name, cx));
        }
        mark(format!("{prefix}s"), section)
    }
}
