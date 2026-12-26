//! Saved secrets no file references, listed for deletion. A value is typed once, masked, and
//! leaves the field with the call that sends it.

use gpui::{
    Context, Entity, IntoElement, ParentElement as _, Render, Styled as _, Subscription, Window,
    div,
};
use gpui_component::input::InputState;
use kira_core::behaviour::action::{AsyncAction, held};
use kira_core::dialogs::confirm::Question;
use kira_core::text::t;
use kira_core::view::config_secrets::{
    SecretEntry, secret_delete_button, secret_set_button, secret_value_input, storage_off,
};
use kira_core::view::dialog_host::submits;
use kira_core::view::layers::{HostLayers, LayerSlot};
use kira_core::work::git_credential::Secret;
use kira_i18n::messages::catalog::{common, workbench};
use kira_query::client::{self, Keep};
use kira_query::key::Key;
use kira_query::query::Query;
use kira_ui::KiraStyle as _;
use kira_ui::Space;
use kira_ui::controls::clipped;
use kira_ui::controls::error_alert;
use kira_ui::controls::inked;
use kira_ui::mark::{mark, text};
use kira_ui::tokens::colours;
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
    /// The entry dialog's save. A closed dialog's failure shows on the list.
    saving: AsyncAction,
    /// A failed delete.
    error: Option<String>,
    /// The entry dialog's place among the overlays: the dialog around it is then not the top one.
    slot: LayerSlot,
    layers: HostLayers,
    _subscriptions: Vec<Subscription>,
}

impl actions::ShowsError for SecretsSection {
    fn show_error(&mut self, error: Option<String>) {
        self.saving.reset();
        self.error = error;
    }
}

impl SecretsSection {
    pub(super) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (value, typed) = secret_value_input(Self::submit, window, cx);
        let config = Key::new(bridge::API_CONFIG_SERVICE_VIEW, &[(); 0])
            .ok()
            .map(|key| Query::new(&key, Keep::WhileOpen, cx));
        let mut subscriptions: Vec<Subscription> =
            config.as_ref().map(|q| q.observe(cx)).into_iter().collect();
        subscriptions.push(typed);
        cx.on_release_in(window, |this: &mut Self, window, cx| {
            this.layers.sync(&mut this.slot, false, window, cx);
        })
        .detach();
        Self {
            config,
            target: None,
            value,
            visible: false,
            saving: AsyncAction::default(),
            error: None,
            slot: LayerSlot::default(),
            layers: HostLayers::of(window, cx),
            _subscriptions: subscriptions,
        }
    }

    fn open(&mut self, target: Target, window: &mut Window, cx: &mut Context<Self>) {
        self.target = Some(target);
        // Never under another secret: an older save's failure is only logged.
        self.saving.abort();
        self.saving.reset();
        self.error = None;
        self.clear(window, cx);
        self.layers.sync(&mut self.slot, true, window, cx);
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
        self.layers.sync(&mut self.slot, false, window, cx);
        cx.notify();
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(target) = self.target.clone() else {
            return;
        };
        let mut value = Secret::default();
        value.set(self.value.read(cx).value().to_string());
        if value.is_empty() || self.saving.pending() {
            return;
        }
        self.error = None;
        let args = ApiSecretArgs {
            name: target.name,
            value: value.take(),
            owner: target.owner,
        };
        self.saving.run_in(
            window,
            cx,
            |this| &mut this.saving,
            move |cx| {
                let call = client::call(bridge::API_CONFIG_SERVICE_SET_SECRET, (args,), cx);
                held(cx, call.wait(), |_, cx| refresh(cx))
            },
            |_, this, window, cx| this.close(window, cx),
        );
    }

    fn shown_error(&self) -> Option<&str> {
        self.saving.error().or(self.error.as_deref())
    }

    fn ask_delete(&mut self, target: Target, window: &mut Window, cx: &mut Context<Self>) {
        let title = t(
            cx,
            common::CONFIG_SECRETS_DELETE_CONFIRM_TITLE,
            &[("name", target.name.clone().into())],
        );
        let body = t(cx, common::CONFIG_SECRETS_DELETE_CONFIRM_BODY, &[]);
        let question = Question::delete(title, body, cx);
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
        let dialog = SecretEntry {
            prefix: "api-secret",
            name: &target.name,
            input: &self.value,
            visible: self.visible,
            error: self.shown_error(),
            blocked: self.saving.pending(),
            pending: false,
        }
        .dialog(|this| &mut this.visible, Self::close, Self::submit, cx)
        .top(self.layers.is_top(&self.slot, cx));
        submits(dialog, Self::submit, cx)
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
        let mut section = div().flex().flex_col().gap_by(Space::S2);
        if rows.is_empty() {
            // An open entry dialog keeps its layer, so it stays drawn.
            let entry = self.target.clone().map(|t| self.set_dialog(&t, cx));
            return section.children(entry).into_any_element();
        }
        let available = storage.as_ref().is_some_and(|s| s.available);
        section = section
            .child(text(t(
                cx,
                workbench::ENVIRONMENTS_VARIABLES_UNUSED_SECRETS_TITLE,
                &[],
            )))
            .child(inked(
                colours::FG_SUBTLE,
                t(
                    cx,
                    common::CONFIG_SECRETS_HINT,
                    &[("ref", "${secret:name}".into())],
                ),
            ));
        if let Some(storage) = storage.filter(|s| !s.available) {
            section = section.child(storage_off("api-secrets-storage-off", storage.reason, cx));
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
                .gap_by(Space::S2)
                .child(clipped(target.name.clone()).flex_1().min_w_0())
                .child(mark(
                    format!("api-secret-unused-{}", target.name),
                    text(t(cx, common::CONFIG_SECRETS_UNUSED_STATUS, &[])),
                ))
                .child(mark(
                    format!("api-secret-state-{}", target.name),
                    text(t(cx, state, &[])),
                ))
                .child(
                    secret_set_button(format!("api-secret-set-{}", target.name), cx)
                        .disabled(!available)
                        .on_press(move |window, cx| {
                            view.update(cx, |this, cx| this.open(edit.clone(), window, cx));
                        }),
                );
            if set {
                row = row.child(
                    secret_delete_button(format!("api-secret-delete-{}", target.name), cx)
                        .on_press(move |window, cx| {
                            deleting.update(cx, |this, cx| {
                                this.ask_delete(remove.clone(), window, cx);
                            });
                        }),
                );
            }
            section = section.child(mark(format!("api-secret-{}", target.name), row));
        }
        let error = self.shown_error().filter(|_| self.target.is_none());
        let error = error.map(str::to_owned);
        section = section.children(error_alert("api-secret-error", error));
        if let Some(target) = self.target.clone() {
            section = section.child(self.set_dialog(&target, cx));
        }
        mark("api-secrets", section).into_any_element()
    }
}
