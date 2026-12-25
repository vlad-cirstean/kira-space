//! A container's live usage: the header cells and the Stats tab.

use std::rc::Rc;

use gpui::{
    AnyElement, App, Entity, IntoElement, ParentElement as _, Styled as _, Window, div, px,
};
use kira_core::text::t;
use kira_i18n::format::{bytes, percent};
use kira_i18n::messages::catalog::{common, docker};
use kira_ui::controls::{KeyValueColumns, KeyValueDensity, key_value_list};
use kira_ui::mark::{mark, text};
use kira_ui::style::{KiraStyle as _, TextSize};
use kira_ui::tokens::{colours, lengths};
use kira_wire::docker::StatsSample;

use super::common::{Measurement, measured_section, muted, section, sparkline, usage_bar};
use super::detail::scroller;
use super::store::Docker;

/// The Stats tab: the measured size, then live CPU, memory and I/O.
pub(super) fn stats_pane(
    store: &Entity<Docker>,
    id: &str,
    running: bool,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let docker_store = store.read(cx);
    let size = docker_store.size(id, cx);
    let measured = size.and_then(|s| s.data.clone());
    let (measuring, error) = (
        size.is_some_and(|s| s.measuring),
        size.and_then(|s| s.error.clone()),
    );
    let samples = docker_store.samples.read(cx);
    let latest = samples.latest.get(id).cloned();
    let history: Vec<StatsSample> = samples
        .history
        .get(id)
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
    let (store, id) = (store.clone(), id.to_owned());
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

/// CPU and memory of a running container, in the detail header.
pub(super) fn live_usage(sample: &StatsSample, cx: &App) -> AnyElement {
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
            None,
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
            Some(latest.mem_limit as f64),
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
    )
    .data_values();
    div()
        .flex()
        .flex_col()
        .gap(px(lengths::S_4))
        .child(section(t(cx, common::METRIC_CPU_LABEL, &[]), cpu))
        .child(section(t(cx, common::METRIC_MEMORY_LABEL, &[]), mem))
        .child(section(t(cx, docker::STATS_IO_TITLE, &[]), io))
        .into_any_element()
}
