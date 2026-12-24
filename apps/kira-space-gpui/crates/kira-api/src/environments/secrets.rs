//! Saved secrets no file references, listed for deletion. A value is typed once, masked, and
//! leaves the field with the call that sends it.

use gpui::{
    AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, Styled as _,
    Subscription, Window, div, px,
};
use gpui_component::input::{InputEvent, InputState};
use kira_core::dialogs::confirm::Tone;
use kira_core::text::t;
use kira_core::work::git_credential::Secret;
use kira_i18n::messages::catalog::{common, workbench};
use kira_query::client::{self, Keep};
use kira_query::error::error_text;
use kira_query::key::Key;
use kira_query::query::Query;
use kira_ui::controls::{AlertVariant, ButtonSize, ButtonVariant, action_button, alert};
use kira_ui::forms::secret_input;
use kira_ui::mark::{mark, text};
use kira_ui::overlay::{DialogSize, dialog};
use kira_ui::tokens::{colours, lengths};
use kira_wire::bridge::{self, ApiConfigView, ApiSecretArgs, ApiSecretNameArgs};

use super::actions;
use super::data::refresh;

#[derive(Clone, PartialEq, Eq)]
struct Target {
    owner: String,
    name: String,
}

pub(super) struct SecretsSection {
    config: Option<Query<ApiConfigView>>,
    target: Option<Target>,
    value: Entity<InputState>,
    visible: bool,
    saving: bool,
    error: Option<String>,
    _subscriptions: Vec<Subscription>,
}

impl actions::ShowsError for SecretsSection {
    fn show_error(&mut self, error: Option<String>) {
        self.error = error;
    }
}

impl SecretsSection {
    pub(super) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let value = cx.new(|cx| InputState::new(window, cx));
        value.update(cx, |state, cx| state.set_masked(true, window, cx));
        let config = Key::new(bridge::API_CONFIG_SERVICE_VIEW, &[(); 0])
            .ok()
            .map(|key| Query::new(&key, Keep::WhileOpen, cx));
        let mut subscriptions: Vec<Subscription> =
            config.as_ref().map(|q| q.observe(cx)).into_iter().collect();
        subscriptions.push(cx.subscribe_in(
            &value,
            window,
            |this, _, event, window, cx| match event {
                InputEvent::PressEnter { .. } => this.submit(window, cx),
                InputEvent::Change => cx.notify(),
                InputEvent::Focus | InputEvent::Blur => {}
            },
        ));
        Self {
            config,
            target: None,
            value,
            visible: false,
            saving: false,
            error: None,
            _subscriptions: subscriptions,
        }
    }

    fn open(&mut self, target: Target, window: &mut Window, cx: &mut Context<Self>) {
        self.target = Some(target);
        self.error = None;
        self.clear(window, cx);
        let focus = self.value.clone();
        window.defer(cx, move |window, cx| {
            focus.update(cx, |state, cx| state.focus(window, cx));
        });
        cx.notify();
    }

    fn clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.visible = false;
        self.value.update(cx, |state, cx| {
            state.set_value("", window, cx);
            state.set_masked(true, window, cx);
        });
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.target = None;
        self.clear(window, cx);
        cx.notify();
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(target) = self.target.clone() else {
            return;
        };
        let mut value = Secret::default();
        value.set(self.value.read(cx).value().to_string());
        if value.is_empty() || self.saving {
            return;
        }
        self.saving = true;
        self.error = None;
        let args = ApiSecretArgs {
            name: target.name,
            value: value.take(),
            owner: target.owner,
        };
        let call = client::call(bridge::API_CONFIG_SERVICE_SET_SECRET, (args,), cx);
        cx.spawn_in(window, async move |this, cx| {
            let result = call.wait().await;
            this.update_in(cx, |this, window, cx| {
                this.saving = false;
                refresh(cx);
                match result {
                    Ok(_) => this.close(window, cx),
                    Err(error) => this.error = Some(error_text(&error)),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn ask_delete(&mut self, target: Target, window: &mut Window, cx: &mut Context<Self>) {
        let title = t(
            cx,
            common::CONFIG_SECRETS_DELETE_CONFIRM_TITLE,
            &[("name", target.name.clone().into())],
        );
        let question = (
            title,
            t(cx, common::CONFIG_SECRETS_DELETE_CONFIRM_BODY, &[]),
            t(cx, common::ACTION_DELETE_LABEL, &[]),
            Tone::Danger,
        );
        actions::confirm(question, cx, window.window_handle(), move |_, cx| {
            let args = ApiSecretNameArgs {
                name: target.name,
                owner: target.owner,
            };
            let call = client::call(bridge::API_CONFIG_SERVICE_DELETE_SECRET, (args,), cx);
            actions::report(call, cx);
        });
    }

    fn set_dialog(&self, target: &Target, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let view = cx.entity();
        let (close, toggle, save) = (view.clone(), view.clone(), view);
        let value = div().flex().flex_col().gap(px(lengths::S_1)).child(text(t(
            cx,
            common::FIELD_VALUE_LABEL,
            &[],
        )));
        let value = value.child(
            secret_input(
                "api-secret-value",
                &self.value,
                t(cx, common::SECRET_SHOW_LABEL, &[]),
            )
            .visible(self.visible)
            .on_toggle(move |_, cx| {
                toggle.update(cx, |this, cx| {
                    this.visible = !this.visible;
                    cx.notify();
                });
            }),
        );
        let title = t(
            cx,
            common::CONFIG_SECRETS_DIALOG_TITLE,
            &[("name", target.name.clone().into())],
        );
        let mut surface = dialog(
            "api-secret-dialog",
            title,
            t(cx, common::ACTION_CLOSE_LABEL, &[]),
        )
        .close_testid("api-secret-close")
        .size(DialogSize::Sm)
        .on_close(move |window, cx| {
            close.update(cx, |this, cx| this.close(window, cx));
        })
        .body(value)
        .body(div().text_color(colours::FG_SUBTLE.hsla()).child(text(t(
            cx,
            common::CONFIG_SECRETS_DIALOG_HINT,
            &[],
        ))));
        if let Some(error) = &self.error {
            surface = surface.body(alert(AlertVariant::Error).child(text(error.clone())));
        }
        surface.footer(
            action_button("api-secret-save")
                .label(t(cx, common::ACTION_SAVE_LABEL, &[]))
                .variant(ButtonVariant::DialogPrimary)
                .size(ButtonSize::KiraLg)
                .disabled(self.saving || self.value.read(cx).value().is_empty())
                .on_press(move |window, cx| {
                    save.update(cx, |this, cx| this.submit(window, cx));
                }),
        )
    }
}

impl Render for SecretsSection {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let data = self.config.as_ref().and_then(|q| q.state(cx).data);
        let (rows, storage) = match data {
            Some(view) => (
                view.secrets
                    .iter()
                    .filter(|s| !s.referenced)
                    .map(|s| (s.owner.clone(), s.name.clone(), s.set))
                    .collect::<Vec<_>>(),
                Some(view.storage.clone()),
            ),
            None => (Vec::new(), None),
        };
        let mut section = div().flex().flex_col().gap(px(lengths::S_2));
        if rows.is_empty() {
            return section.into_any_element();
        }
        let available = storage.as_ref().is_some_and(|s| s.available);
        section = section
            .child(text(t(
                cx,
                workbench::ENVIRONMENTS_VARIABLES_UNUSED_SECRETS_TITLE,
                &[],
            )))
            .child(div().text_color(colours::FG_SUBTLE.hsla()).child(text(t(
                cx,
                common::CONFIG_SECRETS_HINT,
                &[("ref", "${secret:name}".into())],
            ))));
        if let Some(storage) = storage.filter(|s| !s.available) {
            let reason = storage
                .reason
                .filter(|r| !r.is_empty())
                .unwrap_or_else(|| t(cx, common::CONFIG_SECRETS_STORAGE_OFF_HINT, &[]));
            section = section.child(mark(
                "api-secrets-storage-off",
                alert(AlertVariant::Warn).child(text(reason)),
            ));
        }
        for (owner, name, set) in rows {
            let target = Target { owner, name };
            let view = cx.entity();
            let (edit, remove) = (target.clone(), target.clone());
            let deleting = view.clone();
            let state = if set {
                common::CONFIG_SECRETS_SET_STATUS
            } else {
                common::UNSET_STATUS
            };
            let mut row = div()
                .flex()
                .items_center()
                .gap(px(lengths::S_2))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .child(text(target.name.clone())),
                )
                .child(mark(
                    format!("api-secret-unused-{}", target.name),
                    text(t(cx, common::CONFIG_SECRETS_UNUSED_STATUS, &[])),
                ))
                .child(mark(
                    format!("api-secret-state-{}", target.name),
                    text(t(cx, state, &[])),
                ))
                .child(
                    action_button(format!("api-secret-set-{}", target.name))
                        .icon("edit")
                        .label(t(cx, common::CONFIG_SECRETS_SET_LABEL, &[]))
                        .variant(ButtonVariant::Toolbar)
                        .size(ButtonSize::Kira)
                        .disabled(!available)
                        .on_press(move |window, cx| {
                            view.update(cx, |this, cx| this.open(edit.clone(), window, cx));
                        }),
                );
            if set {
                row = row.child(
                    action_button(format!("api-secret-delete-{}", target.name))
                        .icon("trash")
                        .label(t(cx, common::ACTION_DELETE_LABEL, &[]))
                        .variant(ButtonVariant::Toolbar)
                        .size(ButtonSize::Kira)
                        .on_press(move |window, cx| {
                            deleting.update(cx, |this, cx| {
                                this.ask_delete(remove.clone(), window, cx);
                            });
                        }),
                );
            }
            section = section.child(mark(format!("api-secret-{}", target.name), row));
        }
        if let Some(error) = self.error.clone().filter(|_| self.target.is_none()) {
            section = section.child(mark(
                "api-secret-error",
                alert(AlertVariant::Error).child(text(error)),
            ));
        }
        if let Some(target) = self.target.clone() {
            section = section.child(self.set_dialog(&target, cx));
        }
        mark("api-secrets", section).into_any_element()
    }
}
