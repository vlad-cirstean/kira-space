//! Settings > Advanced: the git log level, background agents, log retention, the slow query
//! threshold and prompt notifications.

use gpui::{
    AnyElement, App, Context, Entity, IntoElement, ParentElement as _, Render, Subscription, Window,
};
use kira_core::log;
use kira_core::settings::{SettingsStore, default_settings};
use kira_core::slices::SettingsDraft;
use kira_core::text::t;
use kira_i18n::messages::catalog::{common, space, studio, workbench};
use kira_query::client;
use kira_query::query::Answer as _;
use kira_ui::column;
use kira_ui::controls::field_help;
use kira_ui::controls::{ButtonSize, ButtonVariant, action_button};
use kira_ui::scale::Space;
use kira_wire::agentsvc::Info;
use kira_wire::bridge::{AGENT_SERVICE_INFO, PROMPTS_SERVICE_SEND_TEST};
use kira_wire::model::{AdeSettings, AdvancedPatch, AdvancedSettings};

use super::draft::merged;
use super::rows::{NumberField, Switch, SwitchLook, agent_names, choice, edit, headed, resetter};

const RETENTION: (i64, i64) = (1, 365);
const EXPENSIVE: (i64, i64) = (1_000, 1_000_000_000);

pub(crate) struct AdvancedPane {
    draft: Entity<SettingsDraft>,
    retention: NumberField,
    expensive: NumberField,
    info: super::Followed<Info>,
    _subscriptions: Vec<Subscription>,
}

fn defaults() -> AdvancedSettings {
    default_settings().advanced
}

const IGNORE_REPO_SETTINGS: Switch<AdeSettings> = Switch {
    testid: "settings-ade-headless-sources",
    reset_testid: "settings-reset-ade-headlessSettingSources",
    label: space::SETTINGS_ADVANCED_IGNORE_REPO_SETTINGS_LABEL,
    description: Some(space::SETTINGS_ADVANCED_IGNORE_REPO_SETTINGS_DESCRIPTION),
    get: |a| a.headless_setting_sources == "user",
    set: |p, ignore| {
        let value = if ignore { "user" } else { "all" };
        p.ade.get_or_insert_default().headless_setting_sources = Some(value.to_owned());
    },
};

const NOTIFY_PROMPTS: Switch<AdvancedSettings> = Switch {
    testid: "settings-notify-prompts",
    reset_testid: "settings-reset-advanced-notifyPrompts",
    label: workbench::SETTINGS_NOTIFY_PROMPTS_LABEL,
    description: Some(workbench::SETTINGS_NOTIFY_PROMPTS_DESCRIPTION),
    get: |a| a.notify_prompts,
    set: |p, on| p.advanced.get_or_insert_default().notify_prompts = Some(on),
};

impl AdvancedPane {
    pub(crate) fn new(
        draft: Entity<SettingsDraft>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let retention = NumberField::ranged(
            &draft,
            "settings-oplog-retention",
            (RETENTION, studio::SETTINGS_RANGE_DAYS_STATUS),
            |p, value| p.advanced.get_or_insert_default().op_log_retention_days = Some(value),
            |this: &mut Self| &mut this.retention,
            window,
            cx,
        );
        let expensive = NumberField::ranged(
            &draft,
            "settings-expensive-query-rows",
            (EXPENSIVE, studio::SETTINGS_RANGE_PLAIN_STATUS),
            |p, value| p.advanced.get_or_insert_default().expensive_query_rows = Some(value),
            |this: &mut Self| &mut this.expensive,
            window,
            cx,
        );
        let info = super::Followed::new(AGENT_SERVICE_INFO, cx);
        let subscriptions = vec![cx.observe(&draft, |_, _, cx| cx.notify())];

        Self {
            draft,
            retention,
            expensive,
            info,
            _subscriptions: subscriptions,
        }
    }

    fn write(&self, cx: &mut App, change: impl FnOnce(&mut AdvancedPatch)) {
        edit(&self.draft, cx, |p| {
            change(p.advanced.get_or_insert_default())
        });
    }

    fn log_level(&self, current: &AdvancedSettings, cx: &mut Context<Self>) -> AnyElement {
        let weak = cx.weak_entity();
        let levels = choice(
            "settings-git-log-level",
            &[
                ("off", common::OFF_STATUS),
                ("error", workbench::OP_LOG_ERROR_STATUS),
                ("warn", workbench::SETTINGS_LOG_LEVEL_WARN_OPTION),
                ("info", workbench::SETTINGS_LOG_LEVEL_INFO_OPTION),
                ("debug", workbench::SETTINGS_LOG_LEVEL_DEBUG_OPTION),
            ],
            &current.git_log_level,
            cx,
            move |value, cx| {
                weak.update(cx, |this, cx| {
                    this.write(cx, |p| p.git_log_level = Some(value.to_owned()));
                })
                .ok();
            },
        );
        let reset = resetter(cx, defaults, |this: &mut Self, d, cx| {
            this.write(cx, |p| p.git_log_level = Some(d.git_log_level));
        });
        headed(
            t(cx, space::SETTINGS_ADVANCED_GIT_LOG_LEVEL_LABEL, &[]),
            "settings-reset-advanced-gitLogLevel",
            current.git_log_level == default_settings().advanced.git_log_level,
            cx,
            reset,
            column(Space::S1).child(levels).child(field_help(t(
                cx,
                space::SETTINGS_ADVANCED_GIT_LOG_LEVEL_DESCRIPTION,
                &[],
            ))),
        )
    }

    fn headless(&self, current: &AdeSettings, cx: &mut Context<Self>) -> AnyElement {
        let params = agent_names(self.info.data(cx), cx);
        let look = SwitchLook {
            params: &params,
            ..SwitchLook::default()
        };
        IGNORE_REPO_SETTINGS.render(&self.draft, current, &default_settings().ade, look, cx)
    }

    fn notify_prompts(&self, current: &AdvancedSettings, cx: &mut Context<Self>) -> AnyElement {
        let send = action_button("settings-notify-prompts-test")
            .label(t(cx, common::SEND_TEST_LABEL, &[]))
            .variant(ButtonVariant::Dialog)
            .size(ButtonSize::KiraLg)
            .on_press(|_, cx| {
                let call = client::call(PROMPTS_SERVICE_SEND_TEST, [], cx);
                log::fire(call, "settings", "cannot send the test notification", cx);
            });
        let look = SwitchLook {
            below: Some(send.into_any_element()),
            ..SwitchLook::default()
        };
        let defaults = default_settings().advanced;
        NOTIFY_PROMPTS.render(&self.draft, current, &defaults, look, cx)
    }
}

impl Render for AdvancedPane {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let settings = merged(&SettingsStore::get(cx), &self.draft.read(cx).patch);
        let current = settings.advanced;
        let defaults = default_settings().advanced;
        self.retention
            .show(current.op_log_retention_days, window, cx);
        self.expensive
            .show(current.expensive_query_rows, window, cx);
        let level = self.log_level(&current, cx);
        let headless = self.headless(&settings.ade, cx);
        let retention = self.retention.headed(
            t(cx, studio::SETTINGS_ADVANCED_OP_LOG_RETENTION_LABEL, &[]),
            "settings-reset-advanced-opLogRetentionDays",
            (
                current.op_log_retention_days,
                defaults.op_log_retention_days,
            ),
            None,
            cx,
        );
        let rows_help = t(
            cx,
            studio::SETTINGS_ADVANCED_EXPENSIVE_ROWS_DESCRIPTION,
            &[],
        );
        let expensive = self.expensive.headed(
            t(cx, studio::SETTINGS_ADVANCED_EXPENSIVE_ROWS_LABEL, &[]),
            "settings-reset-advanced-expensiveQueryRows",
            (current.expensive_query_rows, defaults.expensive_query_rows),
            Some(rows_help),
            cx,
        );
        let prompts = self.notify_prompts(&current, cx);
        column(Space::S5)
            .child(level)
            .child(headless)
            .child(retention)
            .child(expensive)
            .child(prompts)
    }
}
