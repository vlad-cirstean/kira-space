//! One container's detail: header with its actions and the overview, logs, stats and inspect tabs.

use std::collections::HashSet;
use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, AppContext as _, ClipboardItem, Context, Entity, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, SharedString, StatefulInteractiveElement as _,
    Styled as _, Subscription, Window, div, px,
};
use kira_core::text::t;
use kira_i18n::format::{bytes, display_value, percent};
use kira_i18n::messages::catalog::{common, docker};
use kira_ui::controls::{
    AlertVariant, BadgeVariant, ButtonSize, ButtonVariant, KeyValueColumns, KeyValueDensity, Tone,
    action_button, alert, badge, empty_state, key_value_list, skeleton, status_dot,
};
use kira_ui::forms::{ToggleItem, toggle_group};
use kira_ui::mark::{mark, text};
use kira_ui::style::{KiraStyle as _, TextSize, Truncate};
use kira_ui::tokens::{colours, lengths};
use kira_wire::docker::{ContainerDetail, StatsSample};

use super::common::{
    Measurement, action_label, date_time, icon_button, instant_ms, measured_section, muted,
    section, sparkline, usage_bar,
};
use super::logs::LogsView;
use super::resource::inspect_block;
use super::store::{Action, DetailTab, Docker};
use super::{published_ports, short_id, state_tone};

pub(super) struct ContainerView {
    store: Entity<Docker>,
    id: String,
    logs: Option<Entity<LogsView>>,
    revealed: HashSet<usize>,
    last_action: Option<Action>,
    _subscription: Subscription,
}

fn badge_variant(tone: Tone) -> BadgeVariant {
    match tone {
        Tone::Ok => BadgeVariant::Ok,
        Tone::Warn => BadgeVariant::Warn,
        Tone::Error => BadgeVariant::Error,
        _ => BadgeVariant::Default,
    }
}

fn tab_key(tab: DetailTab) -> &'static str {
    match tab {
        DetailTab::Overview => "overview",
        DetailTab::Logs => "logs",
        DetailTab::Stats => "stats",
        DetailTab::Inspect => "inspect",
    }
}

impl ContainerView {
    pub(super) fn new(store: Entity<Docker>, id: String, cx: &mut Context<Self>) -> Self {
        let subscription = cx.observe(&store, |_, _, cx| cx.notify());
        Self {
            store,
            id,
            logs: None,
            revealed: HashSet::new(),
            last_action: None,
            _subscription: subscription,
        }
    }

    pub(super) fn id(&self) -> &str {
        &self.id
    }

    fn header(&self, detail: &ContainerDetail, cx: &mut Context<Self>) -> AnyElement {
        let c = &detail.container;
        let running = c.state == "running";
        let docker_store = self.store.read(cx);
        let busy = docker_store.busy.contains(&self.id);
        let live = docker_store
            .stats
            .get(&self.id)
            .filter(|_| running)
            .cloned();
        let tone = state_tone(&c.state);
        let actions = [
            (
                Action::Start,
                "docker-action-start",
                "play",
                !running,
                Some("ok"),
            ),
            (
                Action::Stop,
                "docker-action-stop",
                "debug-stop",
                running,
                Some("error"),
            ),
            (
                Action::Restart,
                "docker-action-restart",
                "debug-restart",
                running,
                None,
            ),
        ];
        let mut buttons = div().flex().items_center().gap(px(lengths::S_2));
        for (action, testid, glyph, allowed, tone) in actions {
            let mine = busy && self.last_action == Some(action);
            let weak = cx.weak_entity();
            let mut button = action_button(testid)
                .icon(glyph)
                .label(action_label(action, cx))
                .variant(ButtonVariant::Toolbar)
                .disabled(!allowed || (busy && !mine))
                .pending(mine)
                .on_press(move |_, cx| {
                    weak.update(cx, |this, cx| {
                        this.last_action = Some(action);
                        let id = this.id.clone();
                        this.store.update(cx, |s, cx| s.act(action, vec![id], cx));
                    })
                    .ok();
                });
            if let Some(tone) = tone {
                button = button.data("tone", tone);
            }
            buttons = buttons.child(button);
        }
        let title = div()
            .flex()
            .items_center()
            .gap(px(lengths::S_3))
            .child(status_dot(tone, false, None))
            .child(mark(
                "docker-detail-name",
                div()
                    .flex_none()
                    .max_w(px(480.0))
                    .truncated(Truncate::End)
                    .text_scale(TextSize::Lg)
                    .child(text(c.name.clone())),
            ))
            .child(
                badge("docker-detail-state")
                    .variant(badge_variant(tone))
                    .label(c.state.clone()),
            )
            .child(div().flex_1())
            .child(buttons);
        let full_id = c.id.clone();
        let copy = icon_button(
            "docker-detail-copy-id",
            "copy",
            t(cx, common::ACTION_COPY_ID_LABEL, &[]),
        )
        .size(ButtonSize::IconSm)
        .on_press(move |_, cx| {
            cx.write_to_clipboard(ClipboardItem::new_string(full_id.clone()));
        });
        let mut meta = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(lengths::S_4))
            .text_scale(TextSize::Sm)
            .text_color(colours::FG_MUTED.hsla())
            .child(mark(
                "docker-detail-image",
                div()
                    .flex_none()
                    .max_w(px(480.0))
                    .truncated(Truncate::End)
                    .child(text(c.image.clone())),
            ))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(lengths::S_1))
                    .child(mark(
                        "docker-detail-id",
                        div().child(text(short_id(&c.id).to_owned())),
                    ))
                    .child(copy),
            );
        if !c.status.is_empty() {
            meta = meta.child(text(c.status.clone()));
        }
        for port in published_ports(c) {
            meta = meta.child(mark(
                "docker-detail-port",
                div().child(text(format!(":{port}"))),
            ));
        }
        if let Some(sample) = live {
            meta = meta.child(div().flex_1()).child(live_usage(&sample, cx));
        }
        div()
            .flex()
            .flex_none()
            .flex_col()
            .gap(px(lengths::S_2))
            .p(px(lengths::S_4))
            .child(title)
            .child(meta)
            .into_any_element()
    }

    fn tabs(&self, tab: DetailTab, cx: &mut Context<Self>) -> AnyElement {
        const TABS: [(DetailTab, &str); 4] = [
            (DetailTab::Overview, "info"),
            (DetailTab::Logs, "output"),
            (DetailTab::Stats, "graph"),
            (DetailTab::Inspect, "json"),
        ];
        let items = TABS
            .iter()
            .map(|&(tab, glyph)| {
                let label = match tab {
                    DetailTab::Overview => common::TAB_OVERVIEW_LABEL,
                    DetailTab::Logs => common::TAB_LOGS_LABEL,
                    DetailTab::Stats => docker::TAB_STATS_LABEL,
                    DetailTab::Inspect => docker::TAB_INSPECT_LABEL,
                };
                ToggleItem {
                    value: SharedString::new_static(tab_key(tab)),
                    label: t(cx, label, &[]).into(),
                    icon: Some(glyph.into()),
                }
            })
            .collect();
        let store = self.store.clone();
        div()
            .flex_none()
            .px(px(lengths::S_4))
            .child(
                toggle_group(
                    "docker-tab",
                    items,
                    vec![SharedString::new_static(tab_key(tab))],
                )
                .on_change(move |values, _, cx| {
                    let Some(&(tab, _)) = TABS
                        .iter()
                        .find(|(t, _)| values.first().is_some_and(|v| v.as_ref() == tab_key(*t)))
                    else {
                        return;
                    };
                    store.update(cx, |s, cx| s.set_tab(tab, cx));
                }),
            )
            .into_any_element()
    }

    fn overview(&self, detail: &ContainerDetail, cx: &mut Context<Self>) -> AnyElement {
        let c = &detail.container;
        let join = |parts: &[String]| display_value(Some(&parts.join(" ")));
        let date_or_dash = |value: &str, cx: &App| {
            let at = (!value.starts_with("0001-"))
                .then(|| instant_ms(value, cx))
                .flatten()
                .and_then(|at| date_time(at, cx));
            display_value(at.as_deref())
        };
        let exit = if c.state == "running" {
            display_value(None)
        } else {
            detail.exit_code.to_string()
        };
        let restart = if detail.restart_policy.is_empty() {
            "no".to_owned()
        } else {
            detail.restart_policy.clone()
        };
        let facts = [
            (common::FIELD_COMMAND_LABEL, join(&detail.command)),
            (docker::FIELD_ENTRYPOINT_LABEL, join(&detail.entrypoint)),
            (
                docker::FIELD_WORKING_FOLDER_LABEL,
                display_value(Some(&detail.working_dir)),
            ),
            (common::USER_LABEL, display_value(Some(&detail.user))),
            (docker::FIELD_RESTART_POLICY_LABEL, restart),
            (
                docker::FIELD_HEALTH_LABEL,
                display_value(Some(&detail.health)),
            ),
            (
                common::CREATED_LABEL,
                display_value(date_time(c.created * 1000, cx).as_deref()),
            ),
            (
                docker::FIELD_STARTED_LABEL,
                date_or_dash(&detail.started_at, cx),
            ),
            (
                docker::FIELD_FINISHED_LABEL,
                date_or_dash(&detail.finished_at, cx),
            ),
            (docker::FIELD_EXIT_CODE_LABEL, exit),
        ];
        let facts: Vec<(String, String)> = facts
            .into_iter()
            .map(|(label, value)| (t(cx, label, &[]), value))
            .collect();
        let mut body = div().flex().flex_col().gap(px(lengths::S_4)).child(section(
            t(cx, common::DETAILS_TITLE, &[]),
            key_value_list(KeyValueDensity::Default, KeyValueColumns::Auto, facts),
        ));

        if !c.ports.is_empty() {
            let lines = c.ports.iter().map(|p| {
                let public = (p.public_port > 0).then(|| {
                    let ip = if p.ip.is_empty() { "0.0.0.0" } else { &p.ip };
                    format!("{ip}:{} -> ", p.public_port)
                });
                let line = format!(
                    "{}{}/{}",
                    public.unwrap_or_default(),
                    p.private_port,
                    p.r#type
                );
                mark("docker-overview-port", div().child(text(line)))
            });
            body = body.child(section(
                t(cx, docker::FIELD_PORTS_LABEL, &[]),
                div().flex().flex_col().children(lines),
            ));
        }
        if !detail.network_attachments.is_empty() {
            let lines = detail.network_attachments.iter().map(|n| {
                let mut address = n.ip_address.clone();
                if !n.aliases.is_empty() {
                    address = format!("{address} ({})", n.aliases.join(", "));
                }
                mark(
                    "docker-overview-network",
                    div()
                        .flex()
                        .gap(px(lengths::S_3))
                        .child(text(n.network.clone()))
                        .child(muted(address)),
                )
            });
            body = body.child(section(
                t(cx, docker::FIELD_NETWORKS_LABEL, &[]),
                div().flex().flex_col().children(lines),
            ));
        }
        if !detail.mounts.is_empty() {
            let lines = detail.mounts.iter().map(|m| {
                let from = if m.name.is_empty() {
                    &m.source
                } else {
                    &m.name
                };
                let kind = if m.rw {
                    m.r#type.clone()
                } else {
                    t(
                        cx,
                        docker::MOUNT_READ_ONLY_LABEL,
                        &[("type", m.r#type.clone().into())],
                    )
                };
                mark(
                    "docker-overview-mount",
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(lengths::S_3))
                        .child(text(format!("{from} -> {}", m.destination)))
                        .child(muted(kind)),
                )
            });
            body = body.child(section(
                t(cx, docker::FIELD_MOUNTS_LABEL, &[]),
                div().flex().flex_col().children(lines),
            ));
        }
        if c.ports.is_empty() && detail.network_attachments.is_empty() && detail.mounts.is_empty() {
            body = body.child(mark(
                "docker-overview-bare",
                muted(t(cx, docker::OVERVIEW_BARE_EMPTY_HINT, &[])),
            ));
        }
        if !detail.env.is_empty() {
            let rows: Vec<AnyElement> = detail
                .env
                .iter()
                .enumerate()
                .map(|(i, entry)| self.env_row(i, entry, cx))
                .collect();
            body = body.child(section(
                t(cx, common::FIELD_ENVIRONMENT_LABEL, &[]),
                div().flex().flex_col().children(rows),
            ));
        }
        if !detail.labels.is_empty() {
            let mut labels: Vec<(&String, &String)> = detail.labels.iter().collect();
            labels.sort();
            body = body.child(section(
                t(cx, common::FIELD_LABELS_LABEL, &[]),
                div().flex().flex_col().children(
                    labels
                        .into_iter()
                        .map(|(k, v)| div().child(text(format!("{k}={v}")))),
                ),
            ));
        }
        scroller("docker-overview", body)
    }

    /// A variable with its value masked until asked for; a hidden value reaches no mark.
    fn env_row(&self, index: usize, entry: &str, cx: &mut Context<Self>) -> AnyElement {
        let (key, value) = entry.split_once('=').unwrap_or((entry, ""));
        let shown = self.revealed.contains(&index);
        let display = if shown {
            value.to_owned()
        } else {
            "••••••••".to_owned()
        };
        let weak = cx.weak_entity();
        let reveal = icon_button(
            "docker-env-reveal",
            if shown { "eye-closed" } else { "eye" },
            t(cx, common::ACTION_REVEAL_LABEL, &[]),
        )
        .size(ButtonSize::IconSm)
        .focus_key(format!("docker-env-reveal-{index}"))
        .pressed(shown)
        .on_press(move |_, cx| {
            weak.update(cx, |this, cx| {
                if !this.revealed.remove(&index) {
                    this.revealed.insert(index);
                }
                cx.notify();
            })
            .ok();
        });
        let secret = value.to_owned();
        let copy = icon_button(
            "docker-env-copy",
            "copy",
            t(cx, common::ACTION_COPY_VALUE_LABEL, &[]),
        )
        .size(ButtonSize::IconSm)
        .focus_key(format!("docker-env-copy-{index}"))
        .on_press(move |_, cx| {
            cx.write_to_clipboard(ClipboardItem::new_string(secret.clone()));
        });
        mark(
            "docker-env-row",
            div()
                .flex()
                .items_center()
                .gap(px(lengths::S_2))
                .child(muted(format!("{key}=")))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncated(Truncate::End)
                        .child(mark("docker-env-value", div().child(text(display)))),
                )
                .child(reveal)
                .child(copy),
        )
        .into_any_element()
    }

    fn stats(&self, running: bool, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let docker_store = self.store.read(cx);
        let size = docker_store.size(&self.id, cx);
        let measured = size.and_then(|s| s.data.clone());
        let (measuring, error) = (
            size.is_some_and(|s| s.measuring),
            size.and_then(|s| s.error.clone()),
        );
        let latest = docker_store.stats.get(&self.id).cloned();
        let history: Vec<StatsSample> = docker_store
            .history
            .get(&self.id)
            .map(|ring| ring.iter().cloned().collect())
            .unwrap_or_default();
        let taken_at = measured.as_ref().map(|s| s.taken_at.clone());
        let size_body = measured.map(|s| {
            div()
                .flex()
                .flex_col()
                .gap(px(lengths::S_2))
                .child(fact(
                    t(cx, docker::SIZE_WRITABLE_LAYER_LABEL, &[]),
                    "docker-size-rw",
                    bytes(s.size_rw as f64),
                ))
                .child(fact(
                    t(cx, docker::SIZE_TOTAL_LABEL, &[]),
                    "docker-size-rootfs",
                    bytes(s.size_root_fs as f64),
                ))
                .into_any_element()
        });
        let store = self.store.clone();
        let id = self.id.clone();
        let size = measured_section(
            Measurement {
                testid: "docker-size",
                title: t(cx, docker::FIELD_SIZE_LABEL, &[]),
                not_measured: t(cx, docker::SIZE_NOT_MEASURED_BODY, &[]),
                taken_at,
                measuring,
                error,
                body: size_body,
            },
            Rc::new(move |_, cx: &mut App| {
                store.update(cx, |s, cx| s.measure_size(&id, cx));
            }),
            t(cx, docker::SIZE_MEASURE_TOOLTIP, &[]),
            window,
            cx,
        );
        let mut body = div().flex().flex_col().gap(px(lengths::S_4)).child(size);
        match latest {
            _ if !running => {
                body = body.child(mark(
                    "docker-stats-stopped",
                    muted(t(cx, docker::STATS_STOPPED_EMPTY_HINT, &[])),
                ));
            }
            None => {
                body = body.child(mark(
                    "docker-stats-waiting",
                    muted(t(cx, docker::STATS_WAITING_LOADING, &[])),
                ));
            }
            Some(latest) => body = body.child(usage_sections(&latest, &history, cx)),
        }
        scroller("docker-stats", body)
    }

    fn content(
        &mut self,
        detail: &ContainerDetail,
        tab: DetailTab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if tab != DetailTab::Logs {
            self.logs = None;
        }
        match tab {
            DetailTab::Overview => self.overview(detail, cx),
            DetailTab::Logs => {
                let (store, id) = (self.store.clone(), self.id.clone());
                self.logs
                    .get_or_insert_with(|| cx.new(|cx| LogsView::new(store, id, window, cx)))
                    .clone()
                    .into_any_element()
            }
            DetailTab::Stats => self.stats(detail.container.state == "running", window, cx),
            DetailTab::Inspect => scroller(
                "docker-inspect-pane",
                inspect_block(&detail.raw, window, cx),
            ),
        }
    }
}

fn live_usage(sample: &StatsSample, cx: &App) -> AnyElement {
    let cell = |label: String, value: String, share: f64| {
        div()
            .flex()
            .items_center()
            .gap(px(lengths::S_2))
            .child(text(label))
            .child(div().text_color(colours::FG.hsla()).child(text(value)))
            .child(div().w(px(40.0)).child(usage_bar(share)))
    };
    mark(
        "docker-detail-live",
        div()
            .flex()
            .items_center()
            .gap(px(lengths::S_4))
            .child(cell(
                t(cx, common::METRIC_CPU_LABEL, &[]),
                percent(sample.cpu_percent),
                sample.cpu_percent,
            ))
            .child(cell(
                t(cx, docker::METRIC_RAM_LABEL, &[]),
                bytes(sample.mem_usage as f64),
                sample.mem_percent,
            )),
    )
    .into_any_element()
}

fn fact(label: String, testid: &'static str, value: String) -> AnyElement {
    div()
        .flex()
        .gap(px(lengths::S_4))
        .child(muted(label))
        .child(mark(testid, div().child(text(value))))
        .into_any_element()
}

fn usage_sections(latest: &StatsSample, history: &[StatsSample], cx: &App) -> AnyElement {
    let samples = i64::try_from(history.len()).unwrap_or(i64::MAX);
    let big = |testid: &'static str, value: String, note: String| {
        div()
            .flex()
            .items_baseline()
            .justify_between()
            .child(mark(
                testid,
                div().text_scale(TextSize::Lg).child(text(value)),
            ))
            .child(muted(note))
    };
    let cpu = div()
        .flex()
        .flex_col()
        .gap(px(lengths::S_2))
        .child(big(
            "docker-stats-cpu",
            percent(latest.cpu_percent),
            t(
                cx,
                docker::STATS_SAMPLES_LABEL,
                &[("count", samples.into())],
            ),
        ))
        .child(sparkline(
            history.iter().map(|s| s.cpu_percent).collect(),
            colours::ACCENT.hsla(),
            px(96.0),
        ));
    let mem = div()
        .flex()
        .flex_col()
        .gap(px(lengths::S_2))
        .child(big(
            "docker-stats-mem",
            bytes(latest.mem_usage as f64),
            t(
                cx,
                docker::STATS_MEM_OF_LABEL,
                &[
                    ("limit", bytes(latest.mem_limit as f64).into()),
                    ("percent", percent(latest.mem_percent).into()),
                ],
            ),
        ))
        .child(sparkline(
            history.iter().map(|s| s.mem_usage as f64).collect(),
            colours::HUE_TEAL.hsla(),
            px(96.0),
        ));
    let pair = |a: u64, b: u64| format!("{} / {}", bytes(a as f64), bytes(b as f64));
    let io = key_value_list(
        KeyValueDensity::Default,
        KeyValueColumns::Auto,
        [
            (
                t(cx, docker::STATS_NETWORK_LABEL, &[]),
                pair(latest.net_rx, latest.net_tx),
            ),
            (
                t(cx, docker::STATS_BLOCK_LABEL, &[]),
                pair(latest.block_read, latest.block_write),
            ),
            (
                t(cx, docker::STATS_PIDS_LABEL, &[]),
                latest.pids.to_string(),
            ),
        ],
    );
    div()
        .flex()
        .flex_col()
        .gap(px(lengths::S_4))
        .child(section(t(cx, common::METRIC_CPU_LABEL, &[]), cpu))
        .child(section(t(cx, common::METRIC_MEMORY_LABEL, &[]), mem))
        .child(section(t(cx, docker::STATS_IO_TITLE, &[]), io))
        .into_any_element()
}

/// A pane that scrolls its content.
pub(super) fn scroller(testid: &'static str, body: impl IntoElement) -> AnyElement {
    let pane = div()
        .id(testid)
        .size_full()
        .overflow_y_scroll()
        .p(px(lengths::S_4))
        .child(body);
    mark(testid, pane).into_any_element()
}

impl Render for ContainerView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let docker_store = self.store.read(cx);
        let tab = docker_store.tab;
        let action_error = docker_store.errors.get(&self.id).cloned();
        let (data, failed) = docker_store.detail().map_or((None, false), |query| {
            let state = query.state(cx);
            (state.data.cloned(), state.error.is_some())
        });
        let Some(detail) = data.filter(|d| d.container.id == self.id) else {
            self.logs = None;
            if !failed {
                return mark(
                    "docker-container-detail",
                    div()
                        .size_full()
                        .flex()
                        .flex_col()
                        .gap(px(lengths::S_3))
                        .p(px(lengths::S_4))
                        .child(skeleton(px(220.0), px(lengths::H_MD)))
                        .child(skeleton(px(420.0), px(16.0))),
                )
                .into_any_element();
            }
            let store = self.store.clone();
            let back = action_button("docker-detail-back")
                .label(t(cx, docker::DETAIL_BACK_TO_OVERVIEW_LABEL, &[]))
                .variant(ButtonVariant::Link)
                .on_press(move |_, cx| {
                    store.update(cx, |s, cx| s.select(None, DetailTab::Overview, cx));
                });
            let missing = empty_state(t(cx, docker::DETAIL_NOT_FOUND_TITLE, &[]))
                .icon("warning")
                .description(t(cx, docker::DETAIL_NOT_FOUND_DESCRIPTION, &[]))
                .fill(true)
                .child(back);
            return mark(
                "docker-container-detail",
                div().size_full().child(mark(
                    "docker-detail-error",
                    div().size_full().child(missing),
                )),
            )
            .into_any_element();
        };
        let header = self.header(&detail, cx);
        let tabs = self.tabs(tab, cx);
        let content = self.content(&detail, tab, window, cx);
        mark(
            "docker-container-detail",
            div()
                .size_full()
                .flex()
                .flex_col()
                .child(header)
                .when_some(action_error, |el, error| {
                    el.child(mark(
                        "docker-action-error",
                        div().child(alert(AlertVariant::Error).child(text(error))),
                    ))
                })
                .child(tabs)
                .child(div().flex_1().min_h_0().child(content)),
        )
        .into_any_element()
    }
}
