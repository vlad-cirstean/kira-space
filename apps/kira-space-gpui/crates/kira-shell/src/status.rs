//! The shell's status bar items: the offered app update and the app's resource use.

use gpui::{
    Context, Div, Entity, IntoElement, ParentElement as _, Render, SharedString, Styled as _,
    Window, div, px,
};
use kira_core::stores::Shared;
use kira_core::text::t;
use kira_core::update::AppUpdate;
use kira_core::view::PRODUCT;
use kira_core::view::overlays::OverlayRegistry;
use kira_core::view::update;
use kira_core::work::app_metrics::AppMetrics;
use kira_i18n::format;
use kira_i18n::messages::catalog::{common, workbench};
use kira_ui::controls::{ButtonSize, ButtonVariant, Tone, action_button};
use kira_ui::mark::{mark, text};
use kira_ui::overlay::tooltip_card;
use kira_ui::row;
use kira_ui::scale::Space;
use kira_ui::spacer;
use kira_ui::style::KiraStyle as _;
use kira_ui::tokens::colours;
use kira_wire::metrics::{Sample, Usage};

/// A row of a status popover's list.
pub(crate) fn popover_row() -> Div {
    row(Space::S2).pad_x(Space::S3).pad_y(Space::S1)
}

pub(crate) struct UpdateItem {
    update: Entity<AppUpdate>,
}

impl UpdateItem {
    pub(crate) fn new(cx: &mut Context<Self>) -> Self {
        let update = update::shared(cx);
        cx.observe(&update, |_, _, cx| cx.notify()).detach();
        Self { update }
    }
}

impl Render for UpdateItem {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.update.read(cx);
        if !state.available() {
            return div().into_any_element();
        }
        let target = state.target_version().to_owned();
        let newest = state.stepped().then(|| state.newest_version().to_owned());
        let current = state.current_version().to_owned();
        let version = [("version", target.clone().into())];
        let mut card = tooltip_card(t(cx, workbench::UPDATE_AVAILABLE_TOOLTIP, &[]))
            .row(t(cx, workbench::UPDATE_NEW_VERSION_LABEL, &[]), target);
        if let Some(newest) = newest {
            card = card.row(t(cx, workbench::UPDATE_NEWEST_LABEL, &[]), newest);
        }
        let card = card
            .row(t(cx, common::INSTALLED_LABEL, &[]), current)
            .hint(t(cx, workbench::UPDATE_AVAILABLE_HINT, &[]));
        action_button("update-available")
            .variant(ButtonVariant::Toolbar)
            .size(ButtonSize::Status)
            .tone(Tone::Info)
            .icon("cloud-download")
            .label(t(cx, workbench::UPDATE_AVAILABLE_LABEL, &version))
            .tooltip(card)
            .on_press(|window, cx| {
                let window = window.window_handle().window_id();
                if let Some(overlays) = OverlayRegistry::of(window, cx) {
                    overlays
                        .update
                        .update(cx, |dialog, cx| dialog.open_dialog(cx));
                }
            })
            .into_any_element()
    }
}

pub(crate) struct MetricsItem {
    metrics: Option<Entity<AppMetrics>>,
}

impl MetricsItem {
    pub(crate) fn new(cx: &mut Context<Self>) -> Self {
        let metrics = Shared::<AppMetrics>::try_get(cx);
        if let Some(metrics) = &metrics {
            cx.observe(metrics, |_, _, cx| cx.notify()).detach();
        }
        Self { metrics }
    }
}

/// The names of the columns and groups of the breakdown, resolved once per render.
#[derive(Clone)]
struct Words {
    headings: [SharedString; 3],
    groups: [SharedString; 4],
}

fn figures(usage: &Usage) -> [SharedString; 3] {
    [
        format::percent(usage.cpu_percent).into(),
        format::bytes(usage.memory_bytes as f64).into(),
        usage.process_count.to_string().into(),
    ]
}

const COLUMNS: [&str; 3] = ["cpu", "memory", "processes"];

fn cells(values: [SharedString; 3], column: bool) -> impl IntoIterator<Item = gpui::AnyElement> {
    values.into_iter().zip(COLUMNS).map(move |(value, id)| {
        let cell = div()
            .w(px(kira_ui::scale::STATUS_CELL_W))
            .flex()
            .justify_end()
            .child(text(value));
        if column {
            mark("app-metrics-cell", cell)
                .data("col", id)
                .into_any_element()
        } else {
            cell.into_any_element()
        }
    })
}

/// App, Agents, Scripts, Total: the three groups are disjoint and the sample's own figures are
/// their sum.
fn breakdown(sample: &Sample, words: &Words) -> gpui::AnyElement {
    let total = Usage {
        cpu_percent: sample.cpu_percent,
        memory_bytes: sample.memory_bytes,
        process_count: sample.process_count,
    };
    let groups = [
        ("app", &sample.app),
        ("agents", &sample.agents),
        ("scripts", &sample.scripts),
        ("total", &total),
    ];
    let head = div()
        .flex()
        .text_color(colours::FG_MUTED.hsla())
        .child(spacer())
        .children(cells(words.headings.clone(), false));
    let rows = groups
        .into_iter()
        .zip(words.groups.clone())
        .map(|((id, usage), label)| {
            let row = div()
                .flex()
                .child(spacer().child(text(label)))
                .children(cells(figures(usage), true));
            mark("app-metrics-row", row).data("group", id)
        });
    mark(
        "app-metrics-breakdown",
        kira_ui::column(Space::S0).child(head).children(rows),
    )
    .into_any_element()
}

impl Render for MetricsItem {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let sample = self
            .metrics
            .as_ref()
            .and_then(|metrics| metrics.read(cx).sample.clone());
        let Some(sample) = sample else {
            return div().into_any_element();
        };
        let cpu = format::percent(sample.cpu_percent);
        let memory = format::bytes(sample.memory_bytes as f64);
        let say = |cx: &Context<Self>, message| SharedString::from(t(cx, message, &[]));
        let words = Words {
            headings: [
                say(cx, common::METRIC_CPU_LABEL),
                say(cx, common::METRIC_MEMORY_LABEL),
                say(cx, workbench::STATUS_BAR_METRICS_PROCESSES_LABEL),
            ],
            groups: [
                say(cx, common::MODULE_APP_LABEL),
                say(cx, common::MODULE_AGENTS_LABEL),
                say(cx, common::MODULE_SCRIPTS_LABEL),
                say(cx, workbench::STATUS_BAR_METRICS_TOTAL_LABEL),
            ],
        };
        let name = t(
            cx,
            workbench::STATUS_BAR_METRICS_ARIA,
            &[
                ("cpu", cpu.clone().into()),
                ("memory", memory.clone().into()),
            ],
        );
        let card = tooltip_card(t(
            cx,
            workbench::STATUS_BAR_METRICS_TOOLTIP,
            &[("app", PRODUCT.into())],
        ))
        .row(
            t(cx, workbench::STATUS_BAR_METRICS_CORES_LABEL, &[]),
            sample.logical_cpus.to_string(),
        )
        .hint(t(cx, workbench::STATUS_BAR_METRICS_INTERVAL_HINT, &[]))
        .body(move || breakdown(&sample, &words));
        let figure = |id: &'static str, value: String, width: f32| {
            mark(
                id,
                div()
                    .min_w(px(width))
                    .flex()
                    .justify_end()
                    .child(text(value)),
            )
        };
        action_button("app-metrics")
            .variant(ButtonVariant::Toolbar)
            .size(ButtonSize::Status)
            .icon("pulse")
            .name(name)
            .tooltip(card)
            .content(
                div()
                    .flex()
                    .gap_by(Space::S2)
                    .child(figure("app-metrics-cpu", cpu, 36.0))
                    .child(kira_ui::controls::toned(
                        kira_ui::controls::Tone::Muted,
                        "·",
                    ))
                    .child(figure("app-metrics-mem", memory, 60.0)),
            )
            .into_any_element()
    }
}
