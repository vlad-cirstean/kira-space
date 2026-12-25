//! The status bar's Claude Code usage limits (ADE module, provider that reports them), and the
//! active provider's names that catalog messages take.

use std::time::Duration;

use gpui::{
    AnyElement, Context, Entity, IntoElement as _, ParentElement as _, Render, Role, SharedString,
    Styled as _, Subscription, Window, div, px,
};
use kira_core::agents::{follow_usage, usage_enabled};
use kira_core::clock::Clock;
use kira_core::mode::ModeStore;
use kira_core::settings::SettingsStore;
use kira_core::slices::SliceWindow;
use kira_core::text::{set_message_defaults, t};
use kira_i18n::messages::catalog::{common, format as units, space};
use kira_i18n::{Arg, Translator, format};
use kira_query::client::{self, Keep};
use kira_query::hydrate::Hydrated;
use kira_query::key::{Key, Prefix};
use kira_query::query::Query;
use kira_ui::controls::{ButtonSize, ButtonVariant, Tone, action_button, progress_toned};
use kira_ui::mark::{mark, text};
use kira_ui::overlay::tooltip_card;
use kira_ui::style::{KiraStyle as _, TextSize};
use kira_ui::timer::Interval;
use kira_ui::tokens::{colours, lengths};
use kira_wire::agentsvc::Info;
use kira_wire::agentusage::Snapshot;
use kira_wire::bridge::AGENT_SERVICE_INFO;

const WARN_AT: f64 = 80.0;
const ERROR_AT: f64 = 95.0;
/// Covers a push the backend rate limited.
const POLL: Duration = Duration::from_secs(60);

pub(crate) struct AgentUsageItem {
    mode: Entity<ModeStore>,
    info: Option<Query<Info>>,
    /// Read from the first time the item is wanted.
    usage: Option<(Hydrated<Snapshot>, Subscription)>,
    provider: String,
    _poll: Interval,
    _subscriptions: Vec<Subscription>,
}

/// One reported limit window.
#[derive(Clone)]
struct Limit {
    key: &'static str,
    short: SharedString,
    label: SharedString,
    long: SharedString,
    percent: f64,
    resets_at: i64,
}

/// One row of the tooltip.
#[derive(Clone)]
struct Line {
    label: SharedString,
    percent: f32,
    used: SharedString,
    note: SharedString,
    tone: Option<Tone>,
}

fn tone_of(percent: f64) -> Option<Tone> {
    if percent >= ERROR_AT {
        Some(Tone::Error)
    } else if percent >= WARN_AT {
        Some(Tone::Warn)
    } else {
        None
    }
}

/// The names messages take as `{agent}`, `{product}`, `{headless}` and `{command}`.
fn name_messages(info: Option<&Info>, cx: &mut gpui::App) {
    let pending = t(cx, common::ORIGIN_AGENT_LABEL, &[]);
    let command = pending.to_lowercase();
    let values = match info {
        Some(info) => [
            info.label.clone(),
            info.product_label.clone(),
            info.headless_label.clone(),
            info.command.clone(),
        ],
        None => [pending.clone(), pending, format!("{command} -p"), command],
    };
    let defaults = ["agent", "product", "headless", "command"]
        .into_iter()
        .zip(values)
        .map(|(name, value)| (name.to_owned(), Arg::from(value)))
        .collect();
    set_message_defaults(defaults, cx);
    cx.refresh_windows();
}

impl AgentUsageItem {
    pub(crate) fn new(win: &SliceWindow, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mode = win.stores.mode.clone();
        let info = Key::new(AGENT_SERVICE_INFO, &[(); 0])
            .ok()
            .map(|key| Query::new(&key, Keep::Idle, cx));
        let mut subscriptions = vec![
            cx.observe(&mode, |this, _, cx| this.sync(cx)),
            SettingsStore::on_change(cx, |this: &mut Self, cx| this.sync(cx)),
            cx.observe_window_activation(window, |this, window, cx| {
                if window.is_window_active() {
                    this.reread(cx);
                }
            }),
        ];
        subscriptions.extend(info.as_ref().map(|query| {
            query.on_change(cx, |this, cx| {
                let info = this.info(cx);
                name_messages(info.as_ref(), cx);
                cx.notify();
            })
        }));
        let mut item = Self {
            mode,
            info,
            usage: None,
            provider: SettingsStore::get(cx).agent.provider,
            _poll: Interval::new(POLL, cx, |this, cx| {
                this.reread(cx);
                cx.notify();
            }),
            _subscriptions: subscriptions,
        };
        name_messages(item.info(cx).as_ref(), cx);
        item.sync(cx);
        item
    }

    fn info(&self, cx: &gpui::App) -> Option<Info> {
        self.info.as_ref().and_then(|q| q.state(cx).data.cloned())
    }

    fn enabled(&self, cx: &gpui::App) -> bool {
        let ade = self.mode.read(cx).active() == "ade";
        usage_enabled(ade, SettingsStore::get(cx).agent.usage_enabled)
    }

    fn sync(&mut self, cx: &mut Context<Self>) {
        let provider = SettingsStore::get(cx).agent.provider;
        if provider != self.provider {
            self.provider = provider;
            client::invalidate(&Prefix::service("AgentService"), cx);
        }
        if self.usage.is_none() && self.enabled(cx) {
            let usage = follow_usage(cx);
            let watch = usage.observe(cx);
            self.usage = Some((usage, watch));
        }
        cx.notify();
    }

    fn reread(&mut self, cx: &mut Context<Self>) {
        if !self.enabled(cx) {
            return;
        }
        if let Some((usage, _)) = &self.usage {
            usage.refetch(cx);
        }
    }

    fn limits(&self, snapshot: Option<&Snapshot>, cx: &gpui::App) -> Vec<Limit> {
        let Some(snapshot) = snapshot.filter(|s| s.state == "ok") else {
            return Vec::new();
        };
        let say = |message, args: &[(&str, Arg)]| SharedString::from(t(cx, message, args));
        let count = |n: i64| [("count", Arg::from(n))];
        [
            (
                "fiveHour",
                say(units::RELATIVE_UNIT_HOUR, &count(5)),
                say(space::SETTINGS_AGENT_USAGE_FIVE_HOUR_LABEL, &[]),
                say(space::SETTINGS_AGENT_USAGE_SESSION_WINDOW_LABEL, &[]),
                snapshot.five_hour.as_ref(),
            ),
            (
                "sevenDay",
                say(units::RELATIVE_UNIT_DAY, &count(7)),
                say(space::SETTINGS_AGENT_USAGE_WEEKLY_LABEL, &[]),
                say(space::SETTINGS_AGENT_USAGE_WEEKLY_LABEL, &[]),
                snapshot.seven_day.as_ref(),
            ),
        ]
        .into_iter()
        .filter_map(|(key, short, label, long, window)| {
            let window = window?;
            Some(Limit {
                key,
                short,
                label,
                long,
                percent: window.used_percent,
                resets_at: window.resets_at,
            })
        })
        .collect()
    }

    fn lines(limits: &[Limit], cx: &gpui::App) -> Vec<Line> {
        let locale = Clock::locale(cx);
        let translator = Translator::new(locale.clone());
        let now = Clock::now(cx).as_millisecond();
        let zone = Clock::zone(cx);
        limits
            .iter()
            .map(|limit| {
                let minutes = ((limit.resets_at - now) as f64 / 60_000.0).round().max(0.0);
                let left = format::compact_duration(&translator, minutes * 60_000.0, false);
                let when = format::date_time(locale, limit.resets_at, &zone).unwrap_or_default();
                let percent = limit.percent.round();
                Line {
                    label: limit.long.clone(),
                    percent: percent as f32,
                    used: t(
                        cx,
                        space::SETTINGS_AGENT_USAGE_USED_STATUS,
                        &[("percent", Arg::from(percent as i64))],
                    )
                    .into(),
                    note: t(
                        cx,
                        space::SETTINGS_AGENT_USAGE_RESETS_STATUS,
                        &[("when", when.into()), ("left", left.into())],
                    )
                    .into(),
                    tone: tone_of(limit.percent),
                }
            })
            .collect()
    }
}

fn tooltip_body(lines: &[Line]) -> AnyElement {
    let muted = colours::FG_MUTED.hsla();
    let rows = lines.iter().map(|line| {
        let used = line.tone.map_or(colours::FG, Tone::colour);
        let term = mark(
            "agent-usage-tip-term",
            div().child(text(line.label.clone())),
        )
        .role(Role::Term, line.label.clone());
        let value = div()
            .flex()
            .flex_col()
            .child(mark(
                "agent-usage-tip-used",
                div()
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(used.hsla())
                    .child(text(line.used.clone())),
            ))
            .child(div().w(px(160.0)).py(px(lengths::S_2)).child(mark(
                "agent-usage-tip-bar",
                div().child(progress_toned(line.percent, line.tone)),
            )))
            .child(mark(
                "agent-usage-tip-reset",
                div().text_color(muted).child(text(line.note.clone())),
            ));
        mark(
            "tooltip-details-row",
            div()
                .flex()
                .gap(px(lengths::S_5))
                .child(div().w(px(96.0)).text_color(muted).child(term))
                .child(value),
        )
        .data("label", line.label.clone())
    });
    div()
        .flex()
        .flex_col()
        .gap(px(lengths::S_2))
        .children(rows)
        .into_any_element()
}

impl Render for AgentUsageItem {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl gpui::IntoElement {
        let reports = self.info(cx).is_some_and(|info| info.usage);
        let Some((usage, _)) = self.usage.as_ref().filter(|_| self.enabled(cx) && reports) else {
            return div().into_any_element();
        };
        let live = usage.state(cx);
        let snapshot = live.value.clone();
        let (failed, loading) = (live.error.is_some(), live.loading);
        let limits = self.limits(snapshot.as_ref(), cx);
        let no_data = SharedString::from(t(cx, space::SETTINGS_AGENT_USAGE_NO_DATA_STATUS, &[]));

        let summary = if limits.is_empty() {
            no_data.to_string()
        } else {
            let parts: Vec<String> = limits
                .iter()
                .map(|limit| {
                    let args = [
                        ("label", Arg::from(limit.label.to_string())),
                        ("percent", Arg::from(limit.percent.round() as i64)),
                    ];
                    t(cx, common::PROGRESS_PERCENT_LABEL, &args)
                })
                .collect();
            let parts: Vec<&str> = parts.iter().map(String::as_str).collect();
            format::join_list(Clock::locale(cx), &parts)
        };
        let name = t(
            cx,
            space::SETTINGS_AGENT_USAGE_ITEM_ARIA,
            &[("summary", summary.into())],
        );

        let source = snapshot.as_ref().filter(|s| s.state == "ok").map(|s| {
            let translator = Translator::new(Clock::locale(cx).clone());
            let now = Clock::now(cx).as_millisecond();
            let when = format::relative(&translator, s.updated_at, now);
            t(
                cx,
                space::SETTINGS_AGENT_USAGE_SOURCE_SESSION_HINT,
                &[("when", when.into())],
            )
        });
        let detail = if failed && limits.is_empty() {
            Some(space::SETTINGS_AGENT_USAGE_READ_FAILED_ERROR)
        } else if snapshot.as_ref().is_some_and(|s| s.state == "waiting") {
            Some(space::SETTINGS_AGENT_USAGE_WAITING_HINT)
        } else if loading && snapshot.is_none() {
            Some(space::SETTINGS_AGENT_USAGE_READING_LOADING)
        } else {
            None
        };
        let hint = source.or_else(|| detail.map(|message| t(cx, message, &[])));

        let lines = Self::lines(&limits, cx);
        let mut card = tooltip_card(t(cx, space::SETTINGS_AGENT_USAGE_LIMITS_TOOLTIP, &[]))
            .testid("agent-usage-tooltip");
        if !lines.is_empty() {
            card = card.body(move || tooltip_body(&lines));
        }
        if let Some(hint) = hint {
            card = card.hint(hint);
        }

        // One colour, no tone: spacing alone separates the parts. The space is for the text a
        // reader gets, as the web's collapsed one is.
        let windows = limits.iter().map(|limit| {
            let value = format!("{}%", limit.percent.round());
            mark(
                "agent-usage-window",
                div()
                    .flex()
                    .items_baseline()
                    .gap(px(lengths::S_3))
                    .child(mark(
                        "agent-usage-label",
                        div().child(text(limit.short.clone())),
                    ))
                    .child(div().absolute().w_0().child(text(" ")))
                    .child(mark("agent-usage-value", div().child(text(value)))),
            )
            .data("window", limit.key)
        });
        let content = mark(
            "agent-usage-text",
            div()
                .flex()
                .items_center()
                .gap(px(lengths::S_6))
                .children(limits.is_empty().then(|| text(no_data.clone())))
                .children(windows),
        );
        let divider = mark(
            "agent-usage-lead-divider",
            div()
                .flex_none()
                .mx(px(lengths::S_1))
                .w(px(1.0))
                .h(px(14.0))
                .bg(kira_ui::controls::tint(colours::FG_SUBTLE, 0.5)),
        );
        div()
            .flex()
            .items_center()
            .gap(px(lengths::S_2))
            .text_scale(TextSize::Xs)
            .child(divider)
            .child(
                action_button("agent-usage-status")
                    .variant(ButtonVariant::Toolbar)
                    .size(ButtonSize::Status)
                    .icon("dashboard")
                    .name(name)
                    .tooltip(card)
                    .content(content),
            )
            .into_any_element()
    }
}
