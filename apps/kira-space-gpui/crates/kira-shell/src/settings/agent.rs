//! Settings > Agent: the provider, keep-awake, notifications, usage and the rules.

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    Styled as _, Subscription, Window, div, prelude::FluentBuilder as _, px,
};
use gpui_component::IndexPath;
use gpui_component::select::{SelectEvent, SelectState};
use kira_core::log;
use kira_core::settings::{SettingsStore, default_settings};
use kira_core::slices::SettingsDraft;
use kira_core::text::t;
use kira_i18n::Arg;
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::{common, space};
use kira_query::client::{self, Keep};
use kira_query::key::Key;
use kira_query::query::Query;
use kira_ui::controls::{ButtonSize, ButtonVariant, action_button};
use kira_ui::forms::{Choice, SelectSize, field, form_select, form_switch};
use kira_ui::mark::{mark, text};
use kira_ui::style::KiraStyle as _;

use super::draft::merged;
use super::{muted, reset_button};
use kira_ui::tokens::lengths;
use kira_wire::agentsvc::{Entry, Info};
use kira_wire::bridge::{AGENT_NOTIFY_SERVICE_SEND_TEST, AGENT_SERVICE_INFO, AGENT_SERVICE_LIST};
use kira_wire::model::{AgentPatch, AgentSettings};

/// One boolean of `agent`.
#[derive(Clone, Copy)]
struct Leaf {
    /// The wire name, in the reset button's test id.
    name: &'static str,
    testid: &'static str,
    label: Message,
    description: Option<Message>,
    get: fn(&AgentSettings) -> bool,
    set: fn(&mut AgentPatch, bool),
}

macro_rules! leaf {
    ($field:ident, $name:literal, $testid:literal, $label:ident, $description:expr) => {
        Leaf {
            name: $name,
            testid: $testid,
            label: space::$label,
            description: $description,
            get: |a| a.$field,
            set: |p, on| p.$field = Some(on),
        }
    };
}

const HERMETIC: Leaf = leaf!(
    hermetic,
    "hermetic",
    "settings-agent-hermetic",
    SETTINGS_AGENT_HERMETIC_LABEL,
    Some(space::SETTINGS_AGENT_HERMETIC_DESCRIPTION)
);
const KEEP_AWAKE: Leaf = leaf!(
    keep_awake_with_agents,
    "keepAwakeWithAgents",
    "settings-agent-keep-awake",
    SETTINGS_AGENT_KEEP_AWAKE_LABEL,
    Some(space::SETTINGS_AGENT_KEEP_AWAKE_DESCRIPTION)
);
/// Master first; the rest are disabled while it is off.
const NOTIFY: [Leaf; 5] = [
    leaf!(
        notify_enabled,
        "notifyEnabled",
        "settings-agent-notify",
        SETTINGS_AGENT_NOTIFY_LABEL,
        Some(space::SETTINGS_AGENT_NOTIFY_DESCRIPTION)
    ),
    leaf!(
        notify_on_finished,
        "notifyOnFinished",
        "settings-agent-notify-finished",
        SETTINGS_AGENT_NOTIFY_FINISHED_LABEL,
        None
    ),
    leaf!(
        notify_on_needs_input,
        "notifyOnNeedsInput",
        "settings-agent-notify-needs-input",
        SETTINGS_AGENT_NOTIFY_NEEDS_INPUT_LABEL,
        None
    ),
    leaf!(
        notify_on_run_ended,
        "notifyOnRunEnded",
        "settings-agent-notify-run-ended",
        SETTINGS_AGENT_NOTIFY_RUN_ENDED_LABEL,
        None
    ),
    leaf!(
        notify_include_message,
        "notifyIncludeMessage",
        "settings-agent-notify-include-message",
        SETTINGS_AGENT_NOTIFY_INCLUDE_MESSAGE_LABEL,
        None
    ),
];
const USAGE: Leaf = leaf!(
    usage_enabled,
    "usageEnabled",
    "settings-agent-usage",
    SETTINGS_AGENT_USAGE_LABEL,
    Some(space::SETTINGS_AGENT_USAGE_DESCRIPTION)
);
const RULES: [Leaf; 3] = [
    leaf!(
        stop_gate,
        "stopGate",
        "settings-agent-stop-gate",
        SETTINGS_AGENT_RULES_STOP_GATE_LABEL,
        Some(space::SETTINGS_AGENT_RULES_STOP_GATE_DESCRIPTION)
    ),
    leaf!(
        confirm_task_create,
        "confirmTaskCreate",
        "settings-agent-confirm-task-create",
        SETTINGS_AGENT_RULES_CONFIRM_TASK_CREATE_LABEL,
        Some(space::SETTINGS_AGENT_RULES_CONFIRM_TASK_CREATE_DESCRIPTION)
    ),
    leaf!(
        step_agents_spawn,
        "stepAgentsSpawn",
        "settings-agent-step-agents-spawn",
        SETTINGS_AGENT_RULES_STEP_AGENTS_SPAWN_LABEL,
        Some(space::SETTINGS_AGENT_RULES_STEP_AGENTS_SPAWN_DESCRIPTION)
    ),
];

type Providers = SelectState<Vec<Choice>>;

pub(crate) struct AgentPane {
    draft: Entity<SettingsDraft>,
    info: Option<Query<Info>>,
    list: Option<Query<Vec<Entry>>>,
    providers: Entity<Providers>,
    /// The ids of the select's rows, in order, and whether each can be picked.
    ids: Vec<(String, bool)>,
    _subscriptions: Vec<Subscription>,
}

impl AgentPane {
    pub(crate) fn new(
        draft: Entity<SettingsDraft>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let info = Key::new(AGENT_SERVICE_INFO, &[(); 0])
            .ok()
            .map(|key| Query::new(&key, Keep::Idle, cx));
        let list = Key::new(AGENT_SERVICE_LIST, &[(); 0])
            .ok()
            .map(|key| Query::new(&key, Keep::Idle, cx));
        let providers = cx.new(|cx| SelectState::new(Vec::new(), None, window, cx));
        let mut subscriptions = vec![
            cx.observe(&draft, |_, _, cx| cx.notify()),
            cx.subscribe(&providers, Self::picked),
        ];
        subscriptions.extend(info.as_ref().map(|q| q.observe(cx)));
        subscriptions.extend(list.as_ref().map(|q| q.observe(cx)));
        Self {
            draft,
            info,
            list,
            providers,
            ids: Vec::new(),
            _subscriptions: subscriptions,
        }
    }

    fn picked(
        &mut self,
        providers: Entity<Providers>,
        _: &SelectEvent<Vec<Choice>>,
        cx: &mut Context<Self>,
    ) {
        let row = providers.read(cx).selected_index(cx).map(|at| at.row);
        if let Some((id, true)) = row.and_then(|row| self.ids.get(row)) {
            let id = id.clone();
            self.write(cx, |p| p.provider = Some(id));
        }
    }

    fn write(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut AgentPatch)) {
        self.draft.update(cx, |draft, cx| {
            change(draft.patch.agent.get_or_insert_default());
            cx.notify();
        });
    }

    /// Keeps the select's rows and its pick in step with the list and the draft.
    fn sync_providers(&mut self, chosen: &str, window: &mut Window, cx: &mut Context<Self>) {
        let entries = self
            .list
            .as_ref()
            .and_then(|q| q.state(cx).data.cloned())
            .unwrap_or_default();
        let ids: Vec<(String, bool)> = entries
            .iter()
            .map(|e| (e.id.clone(), e.available || e.id == chosen))
            .collect();
        let choices: Vec<Choice> = entries
            .iter()
            .map(|e| {
                Choice(if e.available {
                    e.product_label.clone().into()
                } else {
                    t(
                        cx,
                        space::SETTINGS_AGENT_PROVIDER_NOT_FOUND_LABEL,
                        &[("agent", e.product_label.clone().into())],
                    )
                    .into()
                })
            })
            .collect();
        let selected = ids.iter().position(|(id, _)| id == chosen);
        let shown = self.providers.read(cx).selected_index(cx).map(|at| at.row);
        if ids == self.ids && shown == selected {
            return;
        }
        self.ids = ids;
        self.providers.update(cx, |state, cx| {
            state.set_items(choices, window, cx);
            state.set_selected_index(selected.map(IndexPath::new), window, cx);
        });
    }

    /// The names a catalog message takes as `{agent}`, `{product}`, `{headless}` and `{command}`.
    fn names(&self, cx: &App) -> [(&'static str, Arg); 4] {
        let fallback = t(cx, common::ORIGIN_AGENT_LABEL, &[]);
        let info = self.info.as_ref().and_then(|q| q.state(cx).data);
        let name =
            |pick: fn(&Info) -> &str| info.map_or_else(|| fallback.clone(), |i| pick(i).to_owned());
        [
            ("agent", name(|i| &i.label).into()),
            ("product", name(|i| &i.product_label).into()),
            ("headless", name(|i| &i.headless_label).into()),
            ("command", name(|i| &i.command).into()),
        ]
    }

    fn row(
        &self,
        leaf: Leaf,
        current: &AgentSettings,
        disabled: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let on = (leaf.get)(current);
        let at_default = on == (leaf.get)(&default_settings().agent);
        let params = self.names(cx);
        let label = t(cx, leaf.label, &params);
        let weak = cx.weak_entity();
        let change = {
            let weak = weak.clone();
            move |on: bool, _: &mut Window, cx: &mut App| {
                weak.update(cx, |this, cx| this.write(cx, |p| (leaf.set)(p, on)))
                    .ok();
            }
        };
        let reset = move |_: &mut Window, cx: &mut App| {
            weak.update(cx, |this, cx| {
                let value = (leaf.get)(&default_settings().agent);
                this.write(cx, |p| (leaf.set)(p, value));
            })
            .ok();
        };
        let mut body = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .child(text(label.clone()));
        if let Some(description) = leaf.description {
            body = body.child(muted(t(cx, description, &params)));
        }
        div()
            .flex()
            .items_start()
            .gap(px(lengths::S_3))
            .child(
                form_switch(leaf.testid, label)
                    .checked(on)
                    .disabled(disabled)
                    .on_change(change),
            )
            .child(body)
            .child(reset_button(
                format!("settings-reset-agent-{}", leaf.name),
                at_default,
                cx,
                reset,
            ))
            .into_any_element()
    }

    fn send_test(cx: &mut App) {
        let call = client::call(AGENT_NOTIFY_SERVICE_SEND_TEST, [], cx);
        cx.spawn(async move |_| {
            if let Err(error) = call.wait().await {
                log::warn(
                    "settings",
                    "cannot send the test notification",
                    Some(&error),
                );
            }
        })
        .detach();
    }

    fn provider(
        &mut self,
        chosen: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.sync_providers(chosen, window, cx);
        let label = t(cx, common::ORIGIN_AGENT_LABEL, &[]);
        let at_default = chosen == default_settings().agent.provider;
        let picked = self.providers.read(cx).selected_index(cx).is_some();
        let select = picked.then(|| {
            form_select(
                "settings-agent-provider",
                &self.providers,
                label.clone(),
                SelectSize::Kira,
                false,
                false,
            )
        });
        let weak = cx.weak_entity();
        let reset = move |_: &mut Window, cx: &mut App| {
            weak.update(cx, |this, cx| {
                this.write(cx, |p| p.provider = Some(default_settings().agent.provider));
            })
            .ok();
        };
        div()
            .flex()
            .items_start()
            .gap(px(lengths::S_3))
            .child(
                div().flex_1().child(
                    field(label)
                        .description(t(cx, space::SETTINGS_AGENT_PROVIDER_DESCRIPTION, &[]))
                        .children(select),
                ),
            )
            .child(reset_button(
                "settings-reset-agent-provider".to_owned(),
                at_default,
                cx,
                reset,
            ))
            .into_any_element()
    }
}

impl Render for AgentPane {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let current = merged(&SettingsStore::get(cx), &self.draft.read(cx).patch).agent;
        let info = self.info.as_ref().and_then(|q| q.state(cx).data.cloned());
        let hooks = info.as_ref().is_some_and(|i| i.hooks);
        let usage = info.as_ref().is_some_and(|i| i.usage);
        let provider = self.provider(&current.provider, window, cx);
        let mut view = div()
            .flex()
            .flex_col()
            .gap(px(lengths::S_3))
            .child(provider)
            .child(self.row(HERMETIC, &current, false, cx))
            .child(self.row(KEEP_AWAKE, &current, false, cx));
        for (index, leaf) in NOTIFY.into_iter().enumerate() {
            // Finished and needs-input notes come from interactive session events.
            if !hooks && matches!(index, 1 | 2) {
                continue;
            }
            let row = self.row(leaf, &current, index > 0 && !current.notify_enabled, cx);
            view = view.child(div().when(index > 0, |d| d.pl(px(lengths::S_5))).child(row));
        }
        view = view.child(
            div().flex().child(
                action_button("settings-agent-notify-test")
                    .label(t(cx, common::SEND_TEST_LABEL, &[]))
                    .variant(ButtonVariant::Dialog)
                    .size(ButtonSize::KiraLg)
                    .disabled(!current.notify_enabled)
                    .on_press(|_, cx| Self::send_test(cx)),
            ),
        );
        if usage {
            view = view.child(self.row(USAGE, &current, false, cx));
        }
        let mut rules = div()
            .flex()
            .flex_col()
            .gap(px(lengths::S_3))
            .border_t_1()
            .edge()
            .pt(px(lengths::S_4))
            .child(text(t(cx, space::SETTINGS_AGENT_RULES_TITLE, &[])));
        for leaf in RULES {
            rules = rules.child(self.row(leaf, &current, false, cx));
        }
        view.child(mark("settings-agent-rules", rules))
    }
}
