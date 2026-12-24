//! Settings > Cache: the page cache's budget, what it holds and its hit rate, and clearing it.

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    Styled as _, Subscription, Task, Window, div, px,
};
use gpui_component::input::InputState;
use kira_core::log;
use kira_core::settings::{SettingsStore, default_settings};
use kira_core::slices::SettingsDraft;
use kira_core::text::t;
use kira_i18n::format;
use kira_i18n::messages::catalog::studio;
use kira_studio::engine::{self, EngineError};
use kira_studio::frame::{self, CacheStats, Frame, Payload};
use kira_ui::controls::{ButtonSize, ButtonVariant, action_button};
use kira_ui::forms::form_input;
use kira_ui::tokens::{colours, lengths};
use kira_wire::model::CacheSettings;
use serde_json::Value;

use super::draft::merged;
use super::rows::{NumberField, edit, headed, range_error, resetter};

const BUDGET_MB: (i64, i64) = (8, 1024);

fn defaults() -> CacheSettings {
    default_settings().cache
}

/// The engine's answer to one operation on the page cache.
fn ask(op: &'static str, cx: &mut App) -> Option<Task<Result<Vec<u8>, EngineError>>> {
    kira_studio::stream::install(cx);
    Some(engine::engine(cx)?.request(op, Value::Null, cx))
}

fn stats_in(bytes: &[u8]) -> Option<CacheStats> {
    match frame::decode(bytes) {
        Ok(Frame::Response {
            result: Ok(Payload::Cache(stats)),
            ..
        }) => Some(stats),
        _ => None,
    }
}

pub(crate) struct CachePane {
    draft: Entity<SettingsDraft>,
    budget: NumberField,
    usage: Entity<InputState>,
    hit_rate: Entity<InputState>,
    stats: Entity<Option<CacheStats>>,
    reading: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl CachePane {
    pub(crate) fn new(
        draft: Entity<SettingsDraft>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let budget = NumberField::new(
            &draft,
            "settings-cache-budget",
            |value, cx| {
                range_error(
                    value,
                    BUDGET_MB.0,
                    BUDGET_MB.1,
                    studio::SETTINGS_RANGE_MB_STATUS,
                    [("min", BUDGET_MB.0.into()), ("max", BUDGET_MB.1.into())],
                    cx,
                )
            },
            |p, value| p.cache.get_or_insert_default().l2_budget_mb = Some(value),
            |this: &mut Self| &mut this.budget,
            window,
            cx,
        );
        kira_studio::stream::install(cx);
        let stats = kira_studio::stream::cache_stats(cx);
        let subscriptions = vec![
            cx.observe(&draft, |_, _, cx| cx.notify()),
            cx.observe(&stats, |_, _, cx| cx.notify()),
        ];
        let mut pane = Self {
            draft,
            budget,
            usage: cx.new(|cx| InputState::new(window, cx)),
            hit_rate: cx.new(|cx| InputState::new(window, cx)),
            stats,
            reading: None,
            _subscriptions: subscriptions,
        };
        pane.read_stats(cx);
        pane
    }

    fn read_stats(&mut self, cx: &mut Context<Self>) {
        let Some(answer) = ask("cache:stats", cx) else {
            return;
        };
        self.reading = Some(cx.spawn(async move |this, cx| {
            let stats = answer.await.ok().and_then(|bytes| stats_in(&bytes));
            if let Some(stats) = stats {
                this.update(cx, |_, cx| kira_studio::stream::set_cache_stats(stats, cx))
                    .ok();
            }
        }));
    }

    fn clear(&mut self, cx: &mut Context<Self>) {
        let Some(answer) = ask("cache:clear", cx) else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let answer = answer.await;
            this.update(cx, |this, cx| match answer {
                Ok(_) => this.read_stats(cx),
                Err(error) => log::warn("settings", "cannot clear the caches", Some(&error)),
            })
            .ok();
        })
        .detach();
    }

    fn labels(&self, cx: &App) -> (String, String) {
        let dash = || format::display_value(None);
        let stats = self.stats.read(cx);
        let Some(stats) = *stats else {
            return (dash(), dash());
        };
        let total = stats.l2_hits + stats.l2_misses;
        let rate = if total == 0 {
            dash()
        } else {
            let share = f64::from(stats.l2_hits) / f64::from(total) * 100.0;
            format!("{} ({}/{total})", format::percent(share), stats.l2_hits)
        };
        let size = format!(
            "{} / {}",
            format::bytes(stats.l2_bytes),
            format::bytes(stats.l2_budget_bytes)
        );
        (size, rate)
    }
}

fn readout(
    testid: &'static str,
    label: String,
    value: String,
    input: &Entity<InputState>,
    window: &mut Window,
    cx: &mut Context<CachePane>,
) -> AnyElement {
    if input.read(cx).value() != value.as_str() {
        input.update(cx, |input, cx| input.set_value(value, window, cx));
    }
    div()
        .flex()
        .flex_col()
        .gap(px(lengths::S_1))
        .child(
            div()
                .text_color(colours::FG_MUTED.hsla())
                .child(kira_ui::mark::text(label.clone())),
        )
        .child(form_input(testid, input).label(label).disabled(true))
        .into_any_element()
}

impl Render for CachePane {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let current = merged(&SettingsStore::get(cx), &self.draft.read(cx).patch).cache;
        self.budget.show(current.l2_budget_mb, window, cx);
        let reset = resetter(cx, defaults, |this: &mut Self, d, cx| {
            this.budget.reshow();
            edit(&this.draft, cx, |p| {
                p.cache.get_or_insert_default().l2_budget_mb = Some(d.l2_budget_mb);
            });
        });
        let budget = headed(
            t(cx, studio::SETTINGS_CACHE_BUDGET_LABEL, &[]),
            "settings-reset-cache-l2BudgetMb",
            current.l2_budget_mb == defaults().l2_budget_mb,
            cx,
            reset,
            self.budget.render(None, cx),
        );
        let (size, rate) = self.labels(cx);
        let usage = t(cx, studio::SETTINGS_CACHE_USAGE_LABEL, &[]);
        let usage = readout("settings-cache-usage", usage, size, &self.usage, window, cx);
        let hits = t(cx, studio::SETTINGS_CACHE_HIT_RATE_LABEL, &[]);
        let hits = readout(
            "settings-cache-hit-rate",
            hits,
            rate,
            &self.hit_rate,
            window,
            cx,
        );
        let clear = cx.listener(|this, _: &(), _, cx| this.clear(cx));
        div()
            .flex()
            .flex_col()
            .gap(px(lengths::S_4))
            .child(budget)
            .child(usage)
            .child(hits)
            .child(
                div().flex().child(
                    action_button("settings-clear-caches")
                        .label(t(cx, studio::SETTINGS_CACHE_CLEAR_LABEL, &[]))
                        .variant(ButtonVariant::Dialog)
                        .size(ButtonSize::KiraLg)
                        .on_press(move |window, cx| clear(&(), window, cx)),
                ),
            )
    }
}
