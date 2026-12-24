//! The credentials a config file references: entered once, never shown, cleared on close.

use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;

use gpui::{
    App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, SharedString,
    Styled as _, Subscription, Window, div, px,
};
use gpui_component::input::{InputEvent, InputState};
use kira_backend::CallError;
use kira_i18n::messages::catalog::common;
use kira_ui::controls::{
    AlertVariant, BadgeVariant, ButtonSize, ButtonVariant, action_button, alert, badge,
};
use kira_ui::forms::secret_input;
use kira_ui::mark::{mark, text};
use kira_ui::overlay::{DialogSize, dialog};
use kira_ui::tokens::{colours, lengths};

use crate::behaviour::action::AsyncAction;
use crate::dialogs::confirm::{Choice, ConfirmDialog, Question};
use crate::text::t;
use crate::view::overlays::OverlayRegistry;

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
    Set { name: String, value: String },
    Delete { name: String },
}

/// Sends a change and puts the view it answers where the owner reads it.
pub type SecretWrite =
    Rc<dyn Fn(SecretChange, &mut App) -> Pin<Box<dyn Future<Output = Result<(), CallError>>>>>;

/// Section `<prefix>s`, rows `<prefix>-<name>`.
pub struct ConfigSecrets {
    prefix: &'static str,
    hint: SharedString,
    list: SecretList,
    write: SecretWrite,
    /// The secret whose value is being typed.
    target: Option<String>,
    value: Entity<InputState>,
    visible: bool,
    action: AsyncAction,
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
        let value = cx.new(|cx| InputState::new(window, cx));
        value.update(cx, |state, cx| state.set_masked(true, window, cx));
        let subscription =
            cx.subscribe_in(&value, window, |this, _, event, window, cx| match event {
                InputEvent::PressEnter { .. } => this.submit(window, cx),
                InputEvent::Change => cx.notify(),
                InputEvent::Focus | InputEvent::Blur => {}
            });
        Self {
            prefix,
            hint: hint.into(),
            list: SecretList::default(),
            write,
            target: None,
            value,
            visible: false,
            action: AsyncAction::default(),
            _subscription: subscription,
        }
    }

    pub fn show(&mut self, list: SecretList, cx: &mut Context<Self>) {
        if self.list != list {
            self.list = list;
            cx.notify();
        }
    }

    fn open(&mut self, name: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        self.target = name;
        self.visible = false;
        self.action.reset();
        self.value.update(cx, |state, cx| {
            state.set_value("", window, cx);
            state.set_masked(true, window, cx);
        });
        cx.notify();
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let value = self.value.read(cx).value().to_string();
        let Some(name) = self.target.clone().filter(|_| !value.is_empty()) else {
            return;
        };
        let sent = (self.write)(SecretChange::Set { name, value }, cx);
        let window = window.window_handle();
        self.action.run(
            cx,
            |this| &mut this.action,
            |_| sent,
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
        let Some(overlays) = OverlayRegistry::of(window.window_handle().window_id(), cx) else {
            return;
        };
        let question = Question::delete(
            t(
                cx,
                common::CONFIG_SECRETS_DELETE_CONFIRM_TITLE,
                &[("name", name.clone().into())],
            ),
            t(cx, common::CONFIG_SECRETS_DELETE_CONFIRM_BODY, &[]),
            cx,
        );
        let view = cx.weak_entity();
        overlays
            .confirm
            .update(cx, |confirm: &mut ConfirmDialog, cx| {
                confirm.ask(
                    question,
                    move |choice, cx| {
                        if choice != Choice::Confirm {
                            return;
                        }
                        view.update(cx, |this, cx| {
                            let sent = (this.write)(SecretChange::Delete { name }, cx);
                            this.action
                                .run(cx, |this| &mut this.action, |_| sent, |(), _, _| {});
                        })
                        .ok();
                    },
                    cx,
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
        let change = action_button(format!("{prefix}-set"))
            .icon("edit")
            .label(t(cx, common::CONFIG_SECRETS_SET_LABEL, &[]))
            .variant(ButtonVariant::Toolbar)
            .size(ButtonSize::Kira)
            .disabled(!self.list.available)
            .on_press({
                let view = view.clone();
                move |window, cx| {
                    view.update(cx, |this, cx| this.open(Some(edit.clone()), window, cx));
                }
            });
        let delete = set.then(|| {
            action_button(format!("{prefix}-delete"))
                .icon("trash")
                .label(t(cx, common::ACTION_DELETE_LABEL, &[]))
                .variant(ButtonVariant::Toolbar)
                .size(ButtonSize::Kira)
                .on_press(move |window, cx| {
                    view.update(cx, |this, cx| this.ask_delete(remove.clone(), window, cx));
                })
        });
        let body = div()
            .flex()
            .items_center()
            .gap(px(lengths::S_2))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(text(name.clone())),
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
        let prefix = self.prefix;
        let view = cx.entity();
        let (close, toggle, save) = (view.clone(), view.clone(), view);
        let input = secret_input(
            format!("{prefix}-value"),
            &self.value,
            t(cx, common::SECRET_SHOW_LABEL, &[]),
        )
        .visible(self.visible)
        .on_toggle(move |_, cx| {
            toggle.update(cx, |this, cx| {
                this.visible = !this.visible;
                cx.notify();
            });
        });
        let field = div()
            .flex()
            .flex_col()
            .gap(px(lengths::S_1))
            .child(text(t(cx, common::FIELD_VALUE_LABEL, &[])))
            .child(input);
        let title = t(
            cx,
            common::CONFIG_SECRETS_DIALOG_TITLE,
            &[("name", name.to_owned().into())],
        );
        let hint = div().text_color(colours::FG_SUBTLE.hsla()).child(text(t(
            cx,
            common::CONFIG_SECRETS_DIALOG_HINT,
            &[],
        )));
        let mut surface = dialog(
            format!("{prefix}-dialog"),
            title,
            t(cx, common::ACTION_CLOSE_LABEL, &[]),
        )
        .close_testid(format!("{prefix}-close"))
        .size(DialogSize::Sm)
        .on_close(move |window, cx| {
            close.update(cx, |this, cx| this.open(None, window, cx));
        })
        .body(field)
        .body(hint);
        if let Some(error) = self.action.error() {
            surface = surface.body(alert(AlertVariant::Error).child(text(error.to_owned())));
        }
        surface.footer(
            action_button(format!("{prefix}-save"))
                .label(t(cx, common::ACTION_SAVE_LABEL, &[]))
                .variant(ButtonVariant::DialogPrimary)
                .size(ButtonSize::KiraLg)
                .disabled(self.value.read(cx).value().is_empty())
                .pending(self.action.pending())
                .on_press(move |window, cx| {
                    save.update(cx, |this, cx| this.submit(window, cx));
                }),
        )
    }
}

impl Render for ConfigSecrets {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let prefix = self.prefix;
        let muted = colours::FG_SUBTLE.hsla();
        let mut section = div()
            .flex()
            .flex_col()
            .min_w_0()
            .gap(px(lengths::S_2))
            .child(text(t(cx, common::CONFIG_SECRETS_TITLE, &[])))
            .child(div().text_color(muted).child(text(self.hint.clone())));
        if !self.list.available {
            let reason = self
                .list
                .reason
                .clone()
                .unwrap_or_else(|| t(cx, common::CONFIG_SECRETS_STORAGE_OFF_HINT, &[]));
            section = section.child(mark(
                format!("{prefix}s-storage-off"),
                alert(AlertVariant::Warn).child(text(reason)),
            ));
        }
        if self.list.rows.is_empty() {
            section = section.child(mark(
                format!("{prefix}s-none"),
                div()
                    .text_color(muted)
                    .child(text(t(cx, common::CONFIG_SECRETS_NONE_HINT, &[]))),
            ));
        }
        for row in self.list.rows.clone() {
            section = section.child(self.row(&row, cx));
        }
        if self.target.is_none() {
            if let Some(error) = self.action.error() {
                section = section.child(mark(
                    format!("{prefix}-error"),
                    alert(AlertVariant::Error).child(text(error.to_owned())),
                ));
            }
        }
        if let Some(name) = self.target.clone() {
            section = section.child(self.entry(&name, cx));
        }
        mark(format!("{prefix}s"), section)
    }
}
