//! The engine overview: counts, live usage, disk, the container table and the engine's facts.

use super::common::figure;
use gpui_component::h_flex;
use gpui_component::v_flex;
use kira_core::view::query_state::{QueryState, QueryVariant, query_state};
use kira_i18n::message::Message;
use kira_ui::controls::data_text;
use kira_ui::controls::flush_detail_section;
use kira_ui::controls::meter;
use kira_ui::controls::muted;
use kira_ui::controls::muted_sm;
use kira_ui::controls::sized;
use kira_ui::controls::tool_button;
use kira_ui::controls::{cut, muted_of, muted_sm_of};
use kira_ui::forms::section_heading;
use kira_ui::layout::spacer;
use kira_ui::layout::{self, column};
use kira_ui::layout::{grow, row};
use kira_ui::scale::CONTAINER_ROW_H;
use kira_ui::scale::IconSize;
use kira_ui::scale::SECTION_MIN_W;
use kira_ui::scale::SHARE_BAR_H;
use kira_ui::scale::SPARK_H;
use kira_ui::scale::SPINNER;
use kira_ui::scale::Space;
use kira_ui::scale::Width;
use kira_ui::scale::{CONTAINER_NAME_W, CONTAINER_SHARES};
use kira_ui::table::{
    Cell, ColumnWidth, TableColumn, table, table_column, table_head, table_line,
    table_row as cells_row,
};
use std::collections::HashSet;
use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    Pixels, Render, Styled as _, Subscription, Window, div, px,
};
use kira_core::text::t;
use kira_i18n::collate::natural_cmp;
use kira_i18n::format::{bytes, display_value, percent};
use kira_i18n::messages::catalog::{common, docker};
use kira_ui::controls::Tone;
use kira_ui::controls::{
    BadgeVariant, ButtonSize, ButtonVariant, KeyValueColumns, KeyValueDensity, SpinnerIcon,
    action_button, badge, empty_state, key_value_list, spinner, status_dot,
};
use kira_ui::icon;
use kira_ui::list::{ListHandle, ListRow, RowCtx, virtual_list};
use kira_ui::mark::{mark, text};
use kira_ui::style::{KiraStyle as _, TextSize, Truncate, hover_actions};
use kira_ui::tokens::colours;
use kira_wire::docker::{Container, DiskUsage, EngineInfo, StatsSample};

use super::common::{
    Measurement, RowCtl, RowFocus, action_label, endpoint_chip, measured_section, name_words,
    section, sparkline, usage_bar,
};
use super::detail::scroller;
use super::panel::reread_failed;
use super::store::{Action, DetailTab, Docker, Load, Section, watch};
use super::{disk_rows, disk_size_text, published_ports, state_tone, volume_sizes};

/// The hover group of one container row.
const ROW_GROUP: &str = "docker-table-row";

/// Rows of the container table before it scrolls inside itself.
const TABLE_ROWS: usize = 12;

pub(super) struct OverviewView {
    store: Entity<Docker>,
    focus: RowFocus,
    table: ListHandle,
    bulk: Option<Action>,
    _subscriptions: [Subscription; 2],
}

impl OverviewView {
    pub(super) fn new(store: Entity<Docker>, cx: &mut Context<Self>) -> Self {
        let subscriptions = watch(&store, cx);
        Self {
            store,
            focus: RowFocus::default(),
            table: ListHandle::new(),
            bulk: None,
            _subscriptions: subscriptions,
        }
    }

    fn header(&self, engine: &EngineInfo, cx: &mut Context<Self>) -> AnyElement {
        let docker_store = self.store.read(cx);
        let containers = docker_store.containers(cx);
        let running: Vec<String> = containers
            .iter()
            .filter(|c| c.state == "running")
            .map(|c| c.id.clone())
            .collect();
        let stopped: Vec<String> = containers
            .iter()
            .filter(|c| c.state != "running" && c.state != "paused")
            .map(|c| c.id.clone())
            .collect();
        let in_flight = running
            .iter()
            .chain(&stopped)
            .any(|id| docker_store.busy.contains(id));
        let bulk = self.bulk;
        let run = |testid: &'static str,
                   glyph: &'static str,
                   tone: Tone,
                   label: String,
                   action: Action,
                   other: Action,
                   ids: Vec<String>,
                   cx: &mut Context<Self>| {
            let weak = cx.weak_entity();
            action_button(testid)
                .icon(glyph)
                .label(label)
                .variant(ButtonVariant::Toolbar)
                .tone(tone)
                .disabled(ids.is_empty() || (in_flight && bulk == Some(other)))
                .pending(in_flight && bulk == Some(action))
                .on_press(move |_, cx| {
                    weak.update(cx, |this, cx| {
                        this.bulk = Some(action);
                        this.store
                            .update(cx, |s, cx| s.act(action, ids.clone(), cx));
                    })
                    .ok();
                })
        };
        let start = run(
            "docker-start-stopped",
            "play",
            Tone::Ok,
            t(cx, docker::ENGINE_START_STOPPED_LABEL, &[]),
            Action::Start,
            Action::Stop,
            stopped,
            cx,
        );
        let stop = run(
            "docker-stop-all",
            "debug-stop",
            Tone::Error,
            t(cx, common::ACTION_STOP_ALL_LABEL, &[]),
            Action::Stop,
            Action::Start,
            running,
            cx,
        );
        let refresh = action_button("docker-overview-refresh")
            .icon("refresh")
            .label(t(cx, common::ACTION_REFRESH_LABEL, &[]))
            .variant(ButtonVariant::Toolbar)
            .pending(self.store.read(cx).refreshing(cx))
            .on_press(|_, cx| Docker::reread(cx));
        layout::row(Space::S3)
            .flex_none()
            .flex_wrap()
            .pad(Space::S4)
            .child(sized(TextSize::Lg, t(cx, docker::ENGINE_TITLE_TITLE, &[])))
            .child(spacer())
            .child(
                badge("docker-engine-version")
                    .variant(BadgeVariant::Info)
                    .label(engine.version.clone()),
            )
            .child(endpoint_chip(&self.store, cx))
            .child(start)
            .child(stop)
            .child(refresh)
            .into_any_element()
    }

    fn cards(&self, engine: &EngineInfo, cx: &mut Context<Self>) -> AnyElement {
        let docker_store = self.store.read(cx);
        let containers = docker_store.containers(cx);
        let running: HashSet<&str> = containers
            .iter()
            .filter(|c| c.state == "running")
            .map(|c| c.id.as_str())
            .collect();
        let samples = docker_store.samples.read(cx);
        let (mut cpu, mut mem) = (0.0_f64, 0_u64);
        for (id, sample) in &samples.latest {
            if running.contains(id.as_str()) {
                cpu += sample.cpu_percent;
                mem += sample.mem_usage;
            }
        }
        // Rings share one cadence, so aligning them on the newest sample sums them.
        let series = |pick: fn(&StatsSample) -> f64| {
            let rings: Vec<_> = samples
                .history
                .iter()
                .filter(|(id, _)| running.contains(id.as_str()))
                .map(|(_, ring)| ring)
                .collect();
            let length = rings.iter().map(|r| r.len()).max().unwrap_or(0);
            let mut out = vec![0.0; length];
            for ring in rings {
                let offset = length - ring.len();
                for (i, sample) in ring.iter().enumerate() {
                    out[offset + i] += pick(sample);
                }
            }
            out
        };
        let cpu_series = series(|s| s.cpu_percent);
        let mem_series = series(|s| s.mem_usage as f64);
        let counts = [
            docker_store.images(cx).len(),
            docker_store.volumes(cx).len(),
            docker_store.networks(cx).len(),
        ];
        let cpus = engine.cpus.max(1) as f64;
        let cpu_share = cpu / (cpus * 100.0) * 100.0;
        let mem_share = if engine.mem_total > 0 {
            mem as f64 / engine.mem_total as f64 * 100.0
        } else {
            0.0
        };
        let amount = |testid: &'static str, value: String, note: String| {
            figure(layout::row(Space::S2), testid, value, note)
        };
        let of = |total: String| t(cx, docker::ENGINE_OF_LABEL, &[("total", total.into())]);

        let total = (engine.running + engine.paused + engine.stopped).max(1) as f32;
        let part = |count: i64, colour: kira_ui::tokens::Colour| (count as f32 / total, colour);
        let status = column(Space::S4)
            .child(amount(
                "docker-engine-count",
                engine.running.to_string(),
                t(cx, common::STATE_RUNNING_STATUS, &[]),
            ))
            .child(meter(
                px(SHARE_BAR_H),
                [
                    part(engine.running, colours::OK),
                    part(engine.paused, colours::WARN),
                    part(engine.stopped, colours::FG_SUBTLE),
                ],
            ))
            .child(mark(
                "docker-engine-counts",
                muted_sm(t(
                    cx,
                    docker::ENGINE_COUNTS_LABEL,
                    &[
                        ("stopped", engine.stopped.into()),
                        ("paused", engine.paused.into()),
                    ],
                )),
            ));
        let usage = |testid, value, note, share, values, top, colour: kira_ui::tokens::Colour| {
            column(Space::S4)
                .child(amount(testid, value, note))
                .child(usage_bar(share))
                .child(sparkline(values, Some(top), colour.hsla(), px(SPARK_H)))
        };
        let cpu_card = usage(
            "docker-engine-cpu",
            percent(cpu),
            of(percent(cpus * 100.0)),
            cpu_share,
            cpu_series,
            cpus * 100.0,
            colours::ACCENT,
        );
        let mem_card = usage(
            "docker-engine-mem",
            bytes(mem as f64),
            of(bytes(engine.mem_total as f64)),
            mem_share,
            mem_series,
            engine.mem_total as f64,
            colours::HUE_TEAL,
        );
        let links = [
            (
                Section::Images,
                docker::SECTION_IMAGES_LABEL,
                "package",
                "docker-overview-link-images",
            ),
            (
                Section::Volumes,
                docker::SECTION_VOLUMES_LABEL,
                "database",
                "docker-overview-link-volumes",
            ),
            (
                Section::Networks,
                docker::FIELD_NETWORKS_LABEL,
                "globe",
                "docker-overview-link-networks",
            ),
        ];
        let resources = v_flex().children(links.into_iter().zip(counts).map(
            |((target, label, glyph, testid), count)| {
                let store = self.store.clone();
                let label = t(cx, label, &[]);
                action_button(testid)
                    .name(label.clone())
                    .variant(ButtonVariant::Ghost)
                    .size(ButtonSize::KiraLg)
                    .content(
                        layout::row(Space::S4)
                            .w_full()
                            .child(icon(glyph).sized(IconSize::Sm))
                            .child(grow().child(text(label)))
                            .child(muted_sm(count.to_string()))
                            .child(icon("chevron-right").sized(IconSize::Xs)),
                    )
                    .on_press(move |_, cx| {
                        store.update(cx, |s, cx| s.jump(target, cx));
                    })
            },
        ));
        // A grid cell stretches its card to the row's height.
        let holder = |card: AnyElement| grow().min_w(px(SECTION_MIN_W)).grid().child(card);
        let cell = |title: String, body: AnyElement| holder(section(title, body));
        row(Space::S4)
            .items_stretch()
            .flex_wrap()
            .child(cell(
                t(cx, common::FIELD_STATUS_LABEL, &[]),
                status.into_any_element(),
            ))
            .child(cell(
                t(cx, common::METRIC_CPU_LABEL, &[]),
                cpu_card.into_any_element(),
            ))
            .child(cell(
                t(cx, common::METRIC_MEMORY_LABEL, &[]),
                mem_card.into_any_element(),
            ))
            .child(holder(flush_detail_section(
                Some("card"),
                t(cx, docker::ENGINE_RESOURCES_TITLE, &[]),
                None,
                resources,
            )))
            .into_any_element()
    }

    fn disk(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let docker_store = self.store.read(cx);
        let usage = docker_store.disk.data.clone();
        let measuring = docker_store.disk.measuring;
        let error = docker_store.disk.error.clone();
        let taken_at = usage.as_ref().map(|u| u.taken_at.clone());
        let body = usage.map(|u| disk_table(&u, cx));
        let store = self.store.clone();
        measured_section(
            Measurement {
                testid: "docker-disk",
                title: t(cx, docker::DISK_TITLE, &[]),
                not_measured: t(cx, docker::DISK_NOT_MEASURED_BODY, &[]),
                taken_at,
                measuring,
                error,
                body,
            },
            Rc::new(move |_, cx: &mut App| store.update(cx, |s, cx| s.measure_disk(cx))),
            t(cx, docker::DISK_MEASURE_TOOLTIP, &[]),
            window,
            cx,
        )
    }

    fn containers(&self, cx: &mut Context<Self>) -> AnyElement {
        let docker_store = self.store.read(cx);
        let mut rows: Vec<Container> = docker_store.containers(cx).to_vec();
        rows.sort_by(|a, b| {
            (a.state != "running")
                .cmp(&(b.state != "running"))
                .then_with(|| natural_cmp(&a.name, &b.name))
                .then_with(|| a.id.cmp(&b.id))
        });
        match docker_store.load(Section::Containers, cx) {
            Load::Ready => {}
            Load::Loading => return table_state(QueryState::Loading, cx),
            Load::Failed(error, retryable) => {
                return table_state(reread_failed(error, retryable), cx);
            }
        }
        if rows.is_empty() {
            return mark(
                "docker-list-empty",
                div().child(
                    empty_state(t(cx, docker::CONTAINER_NONE_EMPTY, &[]))
                        .icon("server")
                        .description(t(cx, docker::CONTAINER_NONE_EMPTY_HINT, &[])),
                ),
            )
            .into_any_element();
        }
        let height = px(CONTAINER_ROW_H);
        let visible = rows.len().min(TABLE_ROWS);
        let list_rows: Vec<ListRow> = rows
            .iter()
            .map(|c| ListRow::new(c.id.clone(), "docker-table-row"))
            .collect();
        let rows = Rc::new(rows);
        let stats = Rc::new(docker_store.samples.read(cx).latest.clone());
        let busy = Rc::new(docker_store.busy.clone());
        let (focus, handle, store) = (self.focus.clone(), self.table.clone(), self.store.clone());
        let render = {
            let (rows, focus, handle, store) =
                (rows.clone(), focus.clone(), handle.clone(), store.clone());
            move |at: RowCtx, window: &mut Window, cx: &mut App| {
                let container = &rows[at.index];
                let row_focus = focus.claim(&container.id, at.active, &handle, window, cx);
                // The one row in the tab order: the active one, else the first.
                let stop = at.active || (handle.active().is_none() && at.index == 0);
                container_line(
                    container,
                    stats.get(&container.id),
                    stop,
                    RowCtl {
                        busy: busy.contains(&container.id),
                        focus: &row_focus,
                        store: &store,
                    },
                    cx,
                )
            }
        };
        let show = |tab: DetailTab| {
            let (rows, store) = (rows.clone(), store.clone());
            move |index: usize, _: &mut Window, cx: &mut App| {
                if let Some(container) = rows.get(index) {
                    store.update(cx, |s, cx| s.open_container(&container.id, tab, cx));
                }
            }
        };
        let list = virtual_list("docker-table", list_rows, height, render)
            .handle(&handle)
            .on_active_change(focus.follow())
            .on_select(show(DetailTab::Overview))
            .on_move(|_, _, _| {})
            .on_open(show(DetailTab::Logs))
            .into_any_element();
        let list = focus.watch(list);
        v_flex()
            .child(table_head(container_columns(cx)))
            .child(div().h(height * visible as f32).child(list))
            .into_any_element()
    }
}

/// The columns of the container table: its head and every row read these.
fn container_columns(cx: &App) -> [TableColumn; 7] {
    let pad = Space::S4.px() * 2.0;
    let column =
        |label: String, width: Pixels| table_column(label).width(ColumnWidth::Fixed(width));
    // These three share what the others leave, alike in every row.
    let [name, image, ports] = CONTAINER_SHARES;
    let share = |label: String, part: f32| table_column(label).width(ColumnWidth::Weighted(part));
    [
        column(String::new(), Width::W2.px() + pad),
        share(t(cx, common::FIELD_NAME_LABEL, &[]), name),
        share(t(cx, docker::FIELD_IMAGE_LABEL, &[]), image),
        share(t(cx, docker::FIELD_PORTS_LABEL, &[]), ports),
        column(t(cx, common::METRIC_CPU_LABEL, &[]), Width::W28.px() + pad).align_end(),
        column(t(cx, common::METRIC_MEMORY_LABEL, &[]), Width::W35.px()).align_end(),
        column(String::new(), Width::W24.px() + Width::W2.px()).align_end(),
    ]
}

fn table_state(state: QueryState, cx: &App) -> AnyElement {
    let line = query_state(QueryVariant::Inline, state, cx).element();
    mark("docker-table-state", div().child(line)).into_any_element()
}

fn container_line(
    container: &Container,
    sample: Option<&StatsSample>,
    stop: bool,
    ctl: RowCtl,
    cx: &mut App,
) -> AnyElement {
    let RowCtl { busy, focus, store } = ctl;
    let running = container.state == "running";
    let id = container.id.clone();
    let trailing = if busy {
        spinner(SPINNER, SpinnerIcon::Loading, None).into_any_element()
    } else {
        let logs = {
            let (store, id) = (store.clone(), id.clone());
            tool_button(
                "docker-table-logs",
                "output",
                t(cx, common::TAB_LOGS_LABEL, &[]),
            )
            .focus_key(format!("docker-table-logs-{id}"))
            .on_press(move |_, cx| {
                cx.stop_propagation();
                store.update(cx, |s, cx| s.open_container(&id, DetailTab::Logs, cx));
            })
        };
        let (testid, glyph, tone, action) = if running {
            ("docker-table-stop", "debug-stop", Tone::Error, Action::Stop)
        } else {
            ("docker-table-start", "play", Tone::Ok, Action::Start)
        };
        let (store, id) = (store.clone(), id.clone());
        let run = tool_button(testid, glyph, action_label(action, cx))
            .focus_key(format!("{testid}-{id}"))
            .tone(tone)
            .on_press(move |_, cx| {
                cx.stop_propagation();
                store.update(cx, |s, cx| s.act(action, vec![id.clone()], cx));
            });
        hover_actions(
            "docker-table-actions",
            h_flex().items_stretch().child(logs).child(run),
            ROW_GROUP,
            focus,
            false,
        )
        .into_any_element()
    };
    let usage = |value: String, share: f64| {
        v_flex()
            .w_full()
            .items_end()
            .child(text(value))
            .child(usage_bar(share))
            .into_any_element()
    };
    let dash = || {
        muted(if running {
            "…".to_owned()
        } else {
            display_value(None)
        })
        .into_any_element()
    };
    let (cpu, mem) = match sample.filter(|_| running) {
        Some(s) => (
            usage(percent(s.cpu_percent), s.cpu_percent),
            usage(bytes(s.mem_usage as f64), s.mem_percent),
        ),
        None => (dash(), dash()),
    };
    let ports = published_ports(container).join(" ");
    let title = name_words(container, running);
    let name = layout::row(Space::S2)
        .min_w_0()
        .items_baseline()
        .child(
            title
                .flex_none()
                // A name sizes to its text up to here: a shrinking one is measured at passing
                // widths.
                .max_w(px(CONTAINER_NAME_W))
                .truncated(Truncate::End)
                .when(running, |el| el.medium()),
        )
        .when(!container.compose_project.is_empty(), |el| {
            el.child(muted_sm(container.compose_project.clone()))
        });
    let body = table_line(
        container.id.clone(),
        container_columns(cx),
        [
            Cell::element(status_dot(state_tone(&container.state), false, None)),
            Cell::element(name),
            // Clipped, not elided: an ellipsis is shaped at every width a share is tried at.
            Cell::element(muted_of(cut(container.image.clone())).min_w_0()),
            Cell::element(
                muted_sm_of(cut(display_value(Some(&ports))))
                    .font_data()
                    .min_w_0(),
            ),
            Cell::element(cpu),
            Cell::element(mem),
            Cell::element(h_flex().items_stretch().child(trailing)),
        ],
        false,
    )
    .track_focus(focus)
    .group(ROW_GROUP);
    mark("docker-table-row", body)
        .focus(focus)
        .data("name", container.name.clone())
        .data("container-state", container.state.clone())
        .data("tabindex", if stop { "0" } else { "-1" })
        .selected(false)
        .role(gpui::Role::ListBoxOption, container.name.clone())
        .into_any_element()
}

fn disk_table(usage: &DiskUsage, cx: &App) -> AnyElement {
    let number = |title: Message| {
        table_column(t(cx, title, &[]))
            .width(ColumnWidth::Fixed(Width::W24.px()))
            .align_end()
    };
    let mut lines: Vec<_> = disk_rows(usage)
        .into_iter()
        .map(|disk| {
            let c = disk.category;
            cells_row([
                Cell::text(t(cx, disk.label, &[])),
                Cell::data(bytes(c.size as f64)).testid(format!("docker-disk-{}", disk.key)),
                Cell::data(format!("{} ({})", c.count, c.active)),
                Cell::data(bytes(c.reclaimable as f64)),
            ])
        })
        .collect();
    lines.push(cells_row([
        Cell::text(t(cx, docker::DISK_USED_BY_DOCKER_LABEL, &[])).medium(),
        Cell::data(bytes(usage.total as f64))
            .testid("docker-disk-total")
            .medium(),
        Cell::text(""),
        Cell::text(""),
    ]));
    let categories = table(
        "docker-disk-table",
        [
            table_column(""),
            number(docker::FIELD_SIZE_LABEL),
            number(docker::DISK_COUNT_ACTIVE_LABEL),
            number(docker::DISK_RECLAIMABLE_LABEL),
        ],
    )
    .rows(lines);
    let mut out = column(Space::S1).child(categories);
    let volumes = volume_sizes(usage);
    if !volumes.shown.is_empty() {
        out = out.child(section_heading(t(
            cx,
            docker::DISK_VOLUMES_BY_SIZE_LABEL,
            &[],
        )));
        for volume in volumes.shown {
            let body = layout::row(Space::S4)
                .items_baseline()
                .child(
                    grow()
                        .truncated(Truncate::End)
                        .child(text(volume.name.clone())),
                )
                .child(data_text(disk_size_text(volume.size)));
            out = out.child(mark("docker-disk-volume", body).data("name", volume.name.clone()));
        }
        if volumes.more > 0 {
            let more = t(
                cx,
                docker::DISK_MORE_LABEL,
                &[("count", volumes.more.into())],
            );
            out = out.child(mark("docker-disk-more", muted_sm(more)));
        }
    }
    out.into_any_element()
}

impl Render for OverviewView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let docker_store = self.store.read(cx);
        let status = docker_store.status(cx);
        let host = status.map(|s| s.endpoint.host.clone()).unwrap_or_default();
        let Some(engine) = status.and_then(|s| s.engine.clone()) else {
            return mark("docker-engine-overview", div().size_full()).into_any_element();
        };
        let os = if engine.operating_system.is_empty() {
            &engine.os
        } else {
            &engine.operating_system
        };
        let facts = [
            (
                t(cx, common::VERSION_LABEL, &[]),
                t(
                    cx,
                    docker::ENGINE_VERSION_API_LABEL,
                    &[
                        ("version", engine.version.clone().into()),
                        ("api", engine.api_version.clone().into()),
                    ],
                ),
            ),
            (
                t(cx, docker::ENGINE_OS_ARCH_LABEL, &[]),
                format!("{os} / {}", engine.arch),
            ),
            (
                t(cx, docker::ENGINE_KERNEL_LABEL, &[]),
                engine.kernel_version.clone(),
            ),
            (t(cx, docker::EDIT_CPUS_LABEL, &[]), engine.cpus.to_string()),
            (
                t(cx, common::METRIC_MEMORY_LABEL, &[]),
                bytes(engine.mem_total as f64),
            ),
            (t(cx, docker::ENGINE_ENDPOINT_LABEL, &[]), host),
        ];
        let header = self.header(&engine, cx);
        let cards = self.cards(&engine, cx);
        let disk = self.disk(window, cx);
        let containers = self.containers(cx);
        let body = column(Space::S4)
            .child(cards)
            .child(disk)
            .child(flush_detail_section(
                Some("card"),
                t(cx, docker::SECTION_CONTAINERS_LABEL, &[]),
                None,
                containers,
            ))
            .child(section(
                t(cx, docker::ENGINE_ENGINE_TITLE, &[]),
                key_value_list(KeyValueDensity::Default, KeyValueColumns::Auto, facts)
                    .data_values(),
            ));
        mark(
            "docker-engine-overview",
            v_flex().size_full().child(header).child(
                grow()
                    .min_h_0()
                    .child(scroller("docker-overview-scroll", body)),
            ),
        )
        .into_any_element()
    }
}
