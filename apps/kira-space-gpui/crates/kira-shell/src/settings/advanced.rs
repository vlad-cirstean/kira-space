//! Settings > Advanced: the git log level, background agents, log retention, the slow query
//! threshold and prompt notifications.

use gpui::{
    AnyElement, App, Context, Entity, IntoElement, ParentElement as _, Render, Styled as _,
    Subscription, Window, div, px,
};
use kira_core::log;
use kira_core::settings::{SettingsStore, default_settings};
use kira_core::slices::SettingsDraft;
use kira_core::text::t;
use kira_i18n::messages::catalog::{common, space, studio, workbench};
use kira_query::client::{self, Keep};
use kira_query::key::Key;
use kira_query::query::Query;
use kira_ui::controls::{ButtonSize, ButtonVariant, action_button};
use kira_ui::tokens::lengths;
use kira_wire::agentsvc::Info;
use kira_wire::bridge::{AGENT_SERVICE_INFO, PROMPTS_SERVICE_SEND_TEST};
use kira_wire::model::{AdvancedPatch, AdvancedSettings};

use super::draft::merged;
use super::muted;
use super::rows::{NumberField, SwitchRow, agent_names, choice, edit, headed, range_error};

const RETENTION: (i64, i64) = (1, 365);
const EXPENSIVE: (i64, i64) = (1_000, 1_000_000_000);

pub(crate) struct AdvancedPane {
    draft: Entity<SettingsDraft>,
    retention: NumberField,
    expensive: NumberField,
    info: Option<Query<Info>>,
    _subscriptions: Vec<Subscription>,
}

fn count(value: i64) -> kira_i18n::Arg {
    kira_i18n::format::count(&kira_i18n::format::system_locale(), value).into()
}

impl AdvancedPane {
    pub(crate) fn new(
        draft: Entity<SettingsDraft>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let retention = NumberField::new(
            &draft,
            "settings-oplog-retention",
            |value, cx| {
                range_error(
                    value,
                    RETENTION.0,
                    RETENTION.1,
                    studio::SETTINGS_RANGE_DAYS_STATUS,
                    [("min", RETENTION.0.into()), ("max", RETENTION.1.into())],
                    cx,
                )
            },
            |p, value| p.advanced.get_or_insert_default().op_log_retention_days = Some(value),
            |this: &mut Self| &mut this.retention,
            window,
            cx,
        );
        let expensive = NumberField::new(
            &draft,
            "settings-expensive-query-rows",
            |value, cx| {
                range_error(
                    value,
                    EXPENSIVE.0,
                    EXPENSIVE.1,
                    studio::SETTINGS_RANGE_PLAIN_STATUS,
                    [("min", count(EXPENSIVE.0)), ("max", count(EXPENSIVE.1))],
                    cx,
                )
            },
            |p, value| p.advanced.get_or_insert_default().expensive_query_rows = Some(value),
            |this: &mut Self| &mut this.expensive,
            window,
            cx,
        );
        let info = Key::new(AGENT_SERVICE_INFO, &[(); 0])
            .ok()
            .map(|key| Query::new(&key, Keep::Idle, cx));
        let mut subscriptions = vec![cx.observe(&draft, |_, _, cx| cx.notify())];
        subscriptions.extend(info.as_ref().map(|q| q.observe(cx)));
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

    fn resetter(
        cx: &mut Context<Self>,
        reset: fn(&mut Self, &mut App, AdvancedSettings),
    ) -> impl Fn(&mut Window, &mut App) + 'static {
        let weak = cx.weak_entity();
        move |_, cx| {
            weak.update(cx, |this, cx| reset(this, cx, default_settings().advanced))
                .ok();
        }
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
        let reset = Self::resetter(cx, |this, cx, d| {
            this.write(cx, |p| p.git_log_level = Some(d.git_log_level));
        });
        headed(
            t(cx, space::SETTINGS_ADVANCED_GIT_LOG_LEVEL_LABEL, &[]),
            "settings-reset-advanced-gitLogLevel",
            current.git_log_level == default_settings().advanced.git_log_level,
            cx,
            reset,
            div()
                .flex()
                .flex_col()
                .gap(px(lengths::S_1))
                .child(levels)
                .child(muted(t(
                    cx,
                    space::SETTINGS_ADVANCED_GIT_LOG_LEVEL_DESCRIPTION,
                    &[],
                ))),
        )
    }

    fn headless(&self, sources: &str, cx: &mut Context<Self>) -> AnyElement {
        let default = default_settings().ade.headless_setting_sources;
        let weak = cx.weak_entity();
        let change = {
            let weak = weak.clone();
            move |ignore: bool, _: &mut Window, cx: &mut App| {
                let value = if ignore { "user" } else { "all" };
                weak.update(cx, |this, cx| {
                    edit(&this.draft, cx, |p| {
                        p.ade.get_or_insert_default().headless_setting_sources =
                            Some(value.to_owned());
                    });
                })
                .ok();
            }
        };
        let back = default.clone();
        let reset = move |_: &mut Window, cx: &mut App| {
            let value = back.clone();
            weak.update(cx, |this, cx| {
                edit(&this.draft, cx, |p| {
                    p.ade.get_or_insert_default().headless_setting_sources = Some(value);
                });
            })
            .ok();
        };
        SwitchRow {
            testid: "settings-ade-headless-sources",
            reset_testid: "settings-reset-ade-headlessSettingSources".to_owned(),
            label: t(cx, space::SETTINGS_ADVANCED_IGNORE_REPO_SETTINGS_LABEL, &[]),
            description: Some(t(
                cx,
                space::SETTINGS_ADVANCED_IGNORE_REPO_SETTINGS_DESCRIPTION,
                &agent_names(self.info.as_ref().and_then(|q| q.state(cx).data), cx),
            )),
            on: sources == "user",
            disabled: false,
            at_default: sources == default,
        }
        .render(cx, change, reset)
    }

    fn notify_prompts(&self, on: bool, cx: &mut Context<Self>) -> AnyElement {
        let weak = cx.weak_entity();
        let change = move |on: bool, _: &mut Window, cx: &mut App| {
            weak.update(cx, |this, cx| {
                this.write(cx, |p| p.notify_prompts = Some(on));
            })
            .ok();
        };
        let reset = Self::resetter(cx, |this, cx, d| {
            this.write(cx, |p| p.notify_prompts = Some(d.notify_prompts));
        });
        let row = SwitchRow {
            testid: "settings-notify-prompts",
            reset_testid: "settings-reset-advanced-notifyPrompts".to_owned(),
            label: t(cx, workbench::SETTINGS_NOTIFY_PROMPTS_LABEL, &[]),
            description: Some(t(cx, workbench::SETTINGS_NOTIFY_PROMPTS_DESCRIPTION, &[])),
            on,
            disabled: false,
            at_default: on == default_settings().advanced.notify_prompts,
        }
        .render(cx, change, reset);
        div()
            .flex()
            .flex_col()
            .gap(px(lengths::S_2))
            .child(row)
            .child(
                div().flex().child(
                    action_button("settings-notify-prompts-test")
                        .label(t(cx, common::SEND_TEST_LABEL, &[]))
                        .variant(ButtonVariant::Dialog)
                        .size(ButtonSize::KiraLg)
                        .on_press(|_, cx| {
                            let call = client::call(PROMPTS_SERVICE_SEND_TEST, [], cx);
                            log::fire(call, "settings", "cannot send the test notification", cx);
                        }),
                ),
            )
            .into_any_element()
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
        let headless = self.headless(&settings.ade.headless_setting_sources, cx);
        let reset = Self::resetter(cx, |this, cx, d| {
            this.retention.reshow();
            this.write(cx, |p| {
                p.op_log_retention_days = Some(d.op_log_retention_days)
            });
        });
        let retention = headed(
            t(cx, studio::SETTINGS_ADVANCED_OP_LOG_RETENTION_LABEL, &[]),
            "settings-reset-advanced-opLogRetentionDays",
            current.op_log_retention_days == defaults.op_log_retention_days,
            cx,
            reset,
            self.retention.render(None, cx),
        );
        let reset = Self::resetter(cx, |this, cx, d| {
            this.expensive.reshow();
            this.write(cx, |p| {
                p.expensive_query_rows = Some(d.expensive_query_rows)
            });
        });
        let help = t(
            cx,
            studio::SETTINGS_ADVANCED_EXPENSIVE_ROWS_DESCRIPTION,
            &[],
        );
        let expensive = headed(
            t(cx, studio::SETTINGS_ADVANCED_EXPENSIVE_ROWS_LABEL, &[]),
            "settings-reset-advanced-expensiveQueryRows",
            current.expensive_query_rows == defaults.expensive_query_rows,
            cx,
            reset,
            self.expensive.render(Some(help), cx),
        );
        let prompts = self.notify_prompts(current.notify_prompts, cx);
        div()
            .flex()
            .flex_col()
            .gap(px(lengths::S_4))
            .child(level)
            .child(headless)
            .child(retention)
            .child(expensive)
            .child(prompts)
    }
}
