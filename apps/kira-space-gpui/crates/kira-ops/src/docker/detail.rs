//! One container's detail: header with its actions and the overview, logs, stats and inspect tabs.

use kira_ui::{ScrollThumbs as _, ThumbsOf as _};
use std::collections::HashSet;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, AppContext as _, ClipboardItem, Context, Entity, FontWeight,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, ScrollHandle, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, div, px,
};
use kira_core::text::t;
use kira_core::view::tree_panel::row_height;
use kira_i18n::format::display_value;
use kira_i18n::messages::catalog::{common, docker};
use kira_ui::controls::{
    AlertVariant, BadgeVariant, ButtonSize, ButtonVariant, DATA_FONT, KeyValueColumns,
    KeyValueDensity, Tone, action_button, alert, badge, empty_state, key_value_list, skeleton,
    status_dot,
};
use kira_ui::forms::{ToggleItem, ToggleSize, toggle_group};
use kira_ui::mark::{mark, text};
use kira_ui::style::{KiraStyle as _, TextSize, Truncate};
use kira_ui::tokens::{colours, lengths};
use kira_wire::docker::ContainerDetail;

use super::common::{action_label, date_time, icon_button, instant_ms, muted, section};
use super::edit_diff::Section;
use super::edit_view::EditView;
use super::exec::exec_pane;
use super::logs::LogsView;
use super::resource::inspect_block;
use super::stats::{live_usage, stats_pane};
use super::store::{Action, DetailTab, Docker, watch};
use super::{published_ports, short_id, state_tone};

/// Half of the web overview's two column breakpoint of 768 px, less the gap.
const COLUMN_MIN: f32 = 378.0;

pub(super) struct ContainerView {
    store: Entity<Docker>,
    id: String,
    logs: Option<Entity<LogsView>>,
    edit: Option<Entity<EditView>>,
    revealed: HashSet<usize>,
    last_action: Option<Action>,
    _subscriptions: [Subscription; 2],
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
        DetailTab::Terminal => "terminal",
        DetailTab::Stats => "stats",
        DetailTab::Inspect => "inspect",
        DetailTab::Edit => "edit",
    }
}

impl ContainerView {
    pub(super) fn new(store: Entity<Docker>, id: String, cx: &mut Context<Self>) -> Self {
        let subscriptions = watch(&store, cx);
        Self {
            store,
            id,
            logs: None,
            edit: None,
            revealed: HashSet::new(),
            last_action: None,
            _subscriptions: subscriptions,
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
            .samples
            .read(cx)
            .latest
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
                Some(Tone::Ok),
            ),
            (
                Action::Stop,
                "docker-action-stop",
                "debug-stop",
                running,
                Some(Tone::Error),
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
                button = button.tone(tone);
            }
            buttons = buttons.child(button);
        }
        let title = div()
            .flex()
            .items_center()
            .h(px(lengths::CONTROL_H_LG))
            .gap(px(lengths::S_4))
            .child(status_dot(tone, false, None))
            .child(mark(
                "docker-detail-name",
                div()
                    .flex_1()
                    .min_w_0()
                    .truncated(Truncate::End)
                    .text_scale(TextSize::Lg)
                    .font_weight(FontWeight::MEDIUM)
                    .child(text(c.name.clone())),
            ))
            .child(
                badge("docker-detail-state")
                    .variant(badge_variant(tone))
                    .label(c.state.clone()),
            )
            .child(buttons);
        let full_id = c.id.clone();
        let copy = icon_button(
            "docker-detail-copy-id",
            "copy",
            t(cx, common::ACTION_COPY_ID_LABEL, &[]),
        )
        .size(ButtonSize::KiraIcon)
        .on_press(move |_, cx| {
            cx.write_to_clipboard(ClipboardItem::new_string(full_id.clone()));
        });
        let mut meta = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_x(px(lengths::S_5))
            .gap_y(px(lengths::S_2))
            .text_scale(TextSize::Sm)
            .text_color(colours::FG_SUBTLE.hsla())
            .child(mark(
                "docker-detail-image",
                div()
                    .flex_none()
                    .max_w(px(480.0))
                    .truncated(Truncate::End)
                    .child(text(c.image.clone())),
            ))
            .child(mark(
                "docker-detail-id",
                div()
                    .flex()
                    .items_center()
                    .gap(px(lengths::S_2))
                    .child(
                        div()
                            .font_family(DATA_FONT)
                            .child(text(short_id(&c.id).to_owned())),
                    )
                    .child(copy),
            ));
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
            .gap(px(lengths::S_1))
            .px(px(lengths::S_5))
            .py(px(lengths::S_4))
            .child(title)
            .child(meta)
            .into_any_element()
    }

    fn tabs(&self, tab: DetailTab, running: bool, cx: &mut Context<Self>) -> AnyElement {
        const TABS: [(DetailTab, &str); 6] = [
            (DetailTab::Overview, "info"),
            (DetailTab::Logs, "output"),
            (DetailTab::Terminal, "terminal"),
            (DetailTab::Stats, "graph"),
            (DetailTab::Inspect, "json"),
            (DetailTab::Edit, "edit"),
        ];
        let items = TABS
            .iter()
            .map(|&(tab, glyph)| {
                let label = match tab {
                    DetailTab::Overview => common::TAB_OVERVIEW_LABEL,
                    DetailTab::Logs => common::TAB_LOGS_LABEL,
                    DetailTab::Terminal => common::MODULE_TERMINAL_LABEL,
                    DetailTab::Stats => docker::TAB_STATS_LABEL,
                    DetailTab::Inspect => docker::TAB_INSPECT_LABEL,
                    DetailTab::Edit => common::ACTION_EDIT_LABEL,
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
            .py(px(lengths::S_3))
            .child(
                toggle_group(
                    "docker-tab",
                    items,
                    vec![SharedString::new_static(tab_key(tab))],
                )
                .size(ToggleSize::Kira)
                // A stopped container has no shell.
                .disabled_values((!running).then(|| tab_key(DetailTab::Terminal).into()))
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
        let details = section(
            t(cx, common::DETAILS_TITLE, &[]),
            key_value_list(KeyValueDensity::Default, KeyValueColumns::Auto, facts).data_values(),
        );
        let mut body = div().flex().flex_col().gap(px(lengths::S_5)).min_w_0();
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
                muted(t(cx, docker::OVERVIEW_BARE_EMPTY_HINT, &[]))
                    .text_scale(TextSize::Md)
                    .px(px(lengths::S_2)),
            ));
        }
        // Two columns while each keeps half the web's 768 px breakpoint, else one.
        let columns = div()
            .flex()
            .flex_wrap()
            .items_start()
            .gap(px(lengths::S_5))
            .child(
                div()
                    .flex_1()
                    .flex_basis(px(COLUMN_MIN))
                    .min_w_0()
                    .child(details),
            )
            .child(body.flex_1().flex_basis(px(COLUMN_MIN)));
        let mut body = div().flex().flex_col().gap(px(lengths::S_5)).child(columns);
        if !detail.env.is_empty() {
            let rows: Vec<AnyElement> = detail
                .env
                .iter()
                .enumerate()
                .map(|(i, entry)| self.env_row(i, entry, cx))
                .collect();
            body = body.child(section(
                t(cx, common::FIELD_ENVIRONMENT_LABEL, &[]),
                div()
                    .flex()
                    .flex_col()
                    .font_family(DATA_FONT)
                    .children(rows),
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
        .size(ButtonSize::KiraIcon)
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
        .size(ButtonSize::KiraIcon)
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
                .mx(px(-lengths::S_2))
                .pl(px(lengths::S_2))
                .pr(px(lengths::S_3))
                .min_h(row_height(cx))
                .font_family(DATA_FONT)
                .child(muted(format!("{key}=")).text_scale(TextSize::Md))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncated(Truncate::End)
                        .when(!shown, |el| el.text_color(colours::FG_SUBTLE.hsla()))
                        .child(mark("docker-env-value", div().child(text(display)))),
                )
                .child(reveal)
                .child(copy),
        )
        .into_any_element()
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
        if tab != DetailTab::Edit {
            self.edit = None;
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
            DetailTab::Stats => {
                let running = detail.container.state == "running";
                stats_pane(&self.store, &self.id, running, window, cx)
            }
            DetailTab::Terminal => exec_pane(&self.store, &self.id, cx),
            DetailTab::Edit => {
                let (store, id) = (self.store.clone(), self.id.clone());
                self.edit
                    .get_or_insert_with(|| cx.new(|cx| EditView::new(store, id, cx)))
                    .clone()
                    .into_any_element()
            }
            DetailTab::Inspect => scroller(
                "docker-inspect-pane",
                inspect_block(&detail.raw, window, cx),
            ),
        }
    }
}

/// A pane that scrolls its content.
pub(super) fn scroller(testid: &'static str, body: impl IntoElement) -> AnyElement {
    mark(testid, pane(testid, body).thumbs()).into_any_element()
}

/// A [`scroller`] whose position a spec can move, to reach what is below the fold.
pub(super) fn tracked_scroller(
    testid: &'static str,
    handle: &ScrollHandle,
    body: impl IntoElement,
) -> AnyElement {
    let pane = pane(testid, body).track_scroll(handle);
    mark(testid, pane.thumbs_of(handle))
        .scroll(handle)
        .into_any_element()
}

fn pane(testid: &'static str, body: impl IntoElement) -> gpui::Stateful<gpui::Div> {
    div()
        .id(testid)
        .size_full()
        .overflow_y_scroll()
        .p(px(lengths::S_5))
        .child(body)
}

impl Render for ContainerView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let docker_store = self.store.read(cx);
        // The old container goes while the engine replaces it.
        if docker_store.edits.applying.get(&self.id) == Some(&Section::Recreate) {
            self.logs = None;
            self.edit = None;
            let title = t(cx, docker::DETAIL_RECREATING_LOADING, &[]);
            let busy = empty_state(title).loading(true).fill(true);
            return mark(
                "docker-container-detail",
                div()
                    .size_full()
                    .child(busy.testid("docker-detail-recreating")),
            )
            .into_any_element();
        }
        let tab = docker_store.tab;
        let action_error = docker_store.errors.get(&self.id).cloned();
        let (data, failed) = docker_store.detail().map_or((None, false), |query| {
            let state = query.state(cx);
            let failed = state.error.is_some();
            (state.data.filter(|_| !failed).cloned(), failed)
        });
        let Some(detail) = data.filter(|d| d.container.id == self.id) else {
            self.logs = None;
            self.edit = None;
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
        let running = detail.container.state == "running";
        let tab = if tab == DetailTab::Terminal && !running {
            self.store
                .update(cx, |s, cx| s.set_tab(DetailTab::Overview, cx));
            DetailTab::Overview
        } else {
            tab
        };
        let header = self.header(&detail, cx);
        let tabs = self.tabs(tab, running, cx);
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
