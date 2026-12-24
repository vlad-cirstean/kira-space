//! The status bar's running operations: a count, and a popover listing each with its stop. Hidden
//! while nothing runs.

use std::collections::HashMap;
use std::time::Duration;

use gpui::{
    App, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Point,
    Render, SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, Window, div,
    px,
};
use kira_core::clock::Clock;
use kira_core::layout::LayoutStore;
use kira_core::oplog::{self, OpLog};
use kira_core::slices::SliceWindow;
use kira_core::stores::Shared;
use kira_core::tabs::store::TabsStore;
use kira_core::text::t;
use kira_i18n::messages::catalog::{automations, common, workbench};
use kira_i18n::{Translator, format};
use kira_query::client::{self, Keep};
use kira_query::hub;
use kira_query::key::Key;
use kira_query::query::Query;
use kira_studio::connections::Connections;
use kira_ui::controls::{ButtonSize, ButtonVariant, action_button};
use kira_ui::mark::{mark, text};
use kira_ui::overlay::{point_popover, tooltip_card};
use kira_ui::timer::Interval;
use kira_ui::tokens::{colours, lengths};
use kira_wire::bridge::{
    SCRIPT_RUNS_SERVICE_CONFIRM_DECLINE, SCRIPT_RUNS_SERVICE_LIST, SCRIPT_RUNS_SERVICE_STOP,
};
use kira_wire::channels::SCRIPT_RUNS_CHANGED;
use kira_wire::oplog::Record;
use kira_wire::scriptruns::{IdArgs, ListArgs, Run, Trigger};

const RUN_LIMIT: i64 = 200;

struct Row {
    id: String,
    label: String,
    detail: String,
    started: i64,
    stop: Option<Stop>,
}

#[derive(Clone)]
enum Stop {
    Op(String),
    Run(String),
    /// A run still waiting for its confirmation.
    Decline(String),
}

pub(crate) struct RunningOps {
    log: Option<Entity<OpLog>>,
    connections: Entity<Connections>,
    tabs: Entity<TabsStore>,
    layout: Entity<LayoutStore>,
    runs: Option<Query<Vec<Run>>>,
    /// Runs as the channel last told them; newer than the list read.
    pushed: HashMap<String, Run>,
    open: Option<Point<Pixels>>,
    /// Advances the elapsed times while the popover is open.
    tick: Option<Interval>,
    _subscriptions: Vec<Subscription>,
}

impl RunningOps {
    pub(crate) fn new(win: &SliceWindow, cx: &mut Context<Self>) -> Self {
        let log = Shared::<OpLog>::try_get(cx);
        let connections = Connections::shared(cx);
        let tabs = win.stores.tabs.clone();
        let runs = Key::new(
            SCRIPT_RUNS_SERVICE_LIST,
            &(ListArgs {
                limit: RUN_LIMIT,
                task_id: String::new(),
            },),
        )
        .ok()
        .map(|key| Query::new(&key, Keep::Idle, cx));
        let mut subscriptions = vec![
            cx.observe(&connections, |_, _, cx| cx.notify()),
            cx.observe(&tabs, |_, _, cx| cx.notify()),
        ];
        subscriptions.extend(
            log.as_ref()
                .map(|log| cx.observe(log, |_, _, cx| cx.notify())),
        );
        subscriptions.extend(runs.as_ref().map(|runs| runs.observe(cx)));
        let weak = cx.entity().downgrade();
        subscriptions.push(hub::subscribe(SCRIPT_RUNS_CHANGED, cx, move |push, cx| {
            if let Ok(run) = push.payload {
                weak.update(cx, |this: &mut Self, cx| {
                    this.pushed.insert(run.id.clone(), run);
                    cx.notify();
                })
                .ok();
            }
        }));
        Self {
            log,
            connections,
            tabs,
            layout: win.stores.layout.clone(),
            runs,
            pushed: HashMap::new(),
            open: None,
            tick: None,
            _subscriptions: subscriptions,
        }
    }

    /// Background ops are sub-second tracker reads, so they are not listed.
    fn rows(&self, cx: &App) -> Vec<Row> {
        let ops = self.log.iter().flat_map(|log| {
            log.read(cx)
                .records
                .iter()
                .filter(|r| r.status == "running" && !r.background)
                .map(|record| self.op_row(record, cx))
        });
        let listed = self
            .runs
            .as_ref()
            .and_then(|runs| runs.state(cx).data)
            .map_or(&[][..], Vec::as_slice);
        let fresh = self
            .pushed
            .values()
            .filter(|run| listed.iter().all(|held| held.id != run.id));
        let runs = fresh
            .chain(
                listed
                    .iter()
                    .map(|run| self.pushed.get(&run.id).unwrap_or(run)),
            )
            .filter(|run| run.state == "running" || run.state == "waiting")
            .map(|run| run_row(run, cx));
        ops.chain(runs).collect()
    }

    fn op_row(&self, record: &Record, cx: &App) -> Row {
        let stop = record.cancellable.then(|| Stop::Op(record.id.clone()));
        let mut at = Clock::now(cx);
        if let Ok(parsed) = record.started_at.parse() {
            at = parsed;
        }
        let (label, detail) = if record.category == "db" {
            let id = record.connection_id.as_deref().unwrap_or_default();
            let name = self.connections.read(cx).record(id).map(|c| c.name.clone());
            let store = self.tabs.read(cx);
            let tab = record
                .tab_id
                .as_deref()
                .and_then(|id| store.tab(id))
                .and_then(|tab| Some(store.kind(&tab.kind)?.title(tab, cx)));
            let detail = match tab {
                Some(title) => format!("{} \u{b7} {title}", record.kind),
                None => record.kind.clone(),
            };
            (name.unwrap_or_else(|| record.kind.clone()), detail)
        } else {
            let detail = if record.subject.is_empty() {
                &record.repo_name
            } else {
                &record.subject
            };
            (record.kind.clone(), detail.clone())
        };
        Row {
            id: record.id.clone(),
            label,
            detail,
            started: at.as_millisecond(),
            stop,
        }
    }

    fn show(&mut self, at: Option<Point<Pixels>>, cx: &mut Context<Self>) {
        self.open = at;
        self.tick =
            at.map(|_| Interval::new(Duration::from_secs(1), cx, |_: &mut Self, cx| cx.notify()));
        cx.notify();
    }

    fn popover(
        &self,
        rows: Vec<Row>,
        at: Point<Pixels>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let now = Clock::now(cx).as_millisecond();
        let tr = Translator::new(Clock::locale(cx).clone());
        let close = cx.entity();
        let show = cx.entity();
        let layout = self.layout.clone();
        let list = rows.into_iter().map(|row| {
            let elapsed = format::duration(&tr, millis(now - row.started));
            let name = match row.stop {
                Some(_) => t(
                    cx,
                    workbench::STATUS_BAR_OPS_STOP_TOOLTIP,
                    &[("name", row.label.clone().into())],
                ),
                None => t(cx, workbench::STATUS_BAR_OPS_NOT_STOPPABLE_TOOLTIP, &[]),
            };
            let muted = |content: String| {
                div()
                    .truncate()
                    .text_color(colours::FG_MUTED.hsla())
                    .child(text(content))
            };
            let words = div()
                .flex_1()
                .min_w_0()
                .child(div().truncate().child(text(row.label)))
                .children((!row.detail.is_empty()).then(|| muted(row.detail)));
            let stop = row.stop.clone();
            let button = action_button("status-ops-stop")
                .icon("debug-stop")
                .name(name.clone())
                .variant(ButtonVariant::Toolbar)
                .size(ButtonSize::IconSm)
                .disabled(stop.is_none())
                .focus_key(format!("status-ops-stop:{}", row.id))
                .tooltip(tooltip_card(name))
                .on_press(move |_, cx| {
                    if let Some(stop) = &stop {
                        halt(stop, cx);
                    }
                });
            let line = div()
                .flex()
                .items_center()
                .gap(px(lengths::S_2))
                .px(px(lengths::S_3))
                .py(px(lengths::S_1))
                .child(words)
                .child(muted(elapsed).flex_none())
                .child(button);
            mark("status-ops-row", line).data("op-id", row.id)
        });
        let open = action_button("status-ops-open")
            .icon("link-external")
            .label(t(cx, workbench::STATUS_BAR_OPS_OPEN_LABEL, &[]))
            .variant(ButtonVariant::Toolbar)
            .on_press(move |_, cx| {
                show.update(cx, |this, cx| this.show(None, cx));
                layout.update(cx, |layout, cx| layout.show_operations_panel(cx));
            });
        point_popover("status-ops-popover", at)
            .flush(true)
            .on_close(move |_, cx| close.update(cx, |this, cx| this.show(None, cx)))
            .child(
                div()
                    .px(px(lengths::S_3))
                    .py(px(lengths::S_2))
                    .child(text(t(cx, workbench::STATUS_BAR_OPS_TITLE, &[]))),
            )
            .child(
                div()
                    .id("status-ops-list")
                    .flex()
                    .flex_col()
                    .max_h(px(320.0))
                    .overflow_y_scroll()
                    .children(list),
            )
            .child(div().px(px(lengths::S_3)).py(px(lengths::S_2)).child(open))
    }
}

impl Render for RunningOps {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let rows = self.rows(cx);
        if rows.is_empty() {
            self.open = None;
            self.tick = None;
            return div().into_any_element();
        }
        let count = i64::try_from(rows.len()).unwrap_or(i64::MAX);
        let aria = t(
            cx,
            workbench::STATUS_BAR_OPS_ARIA,
            &[("count", kira_i18n::Arg::Count(count))],
        );
        let card = tooltip_card(t(cx, workbench::STATUS_BAR_OPS_TITLE, &[])).hint(t(
            cx,
            workbench::STATUS_BAR_OPS_OPEN_HINT,
            &[],
        ));
        let shown = format::count(Clock::locale(cx), count);
        let view = cx.entity();
        let item = action_button("status-ops")
            .variant(ButtonVariant::Toolbar)
            .size(ButtonSize::Status)
            .icon("run-all")
            .content(div().child(text(SharedString::from(shown))))
            .name(aria)
            .tooltip(card)
            .on_press(move |window, cx| {
                let at = window.mouse_position();
                view.update(cx, |this, cx| {
                    let at = this.open.is_none().then_some(at);
                    this.show(at, cx);
                });
            });
        let popover = self.open.map(|at| self.popover(rows, at, cx));
        div().child(item).children(popover).into_any_element()
    }
}

fn millis(ms: i64) -> f64 {
    f64::from(u32::try_from(ms.max(0)).unwrap_or(u32::MAX))
}

fn run_row(run: &Run, cx: &App) -> Row {
    let detail = if run.task_title.is_empty() {
        trigger_words(run, cx)
    } else {
        run.task_title.clone()
    };
    let stop = if run.state == "waiting" {
        Stop::Decline(run.id.clone())
    } else {
        Stop::Run(run.id.clone())
    };
    Row {
        id: format!("run:{}", run.id),
        label: run.script_name.clone(),
        detail,
        started: run.started_at.unwrap_or(run.created_at),
        stop: Some(stop),
    }
}

fn trigger_words(run: &Run, cx: &App) -> String {
    let message = if run.trigger == Trigger::ADE {
        return t(
            cx,
            automations::RUN_TRIGGER_ADE_LABEL,
            &[("task", run.task_title.clone().into())],
        );
    } else if run.trigger == Trigger::SCHEDULED {
        automations::RUN_TRIGGER_SCHEDULED_LABEL
    } else if run.trigger == Trigger::MCP {
        automations::RUN_TRIGGER_MCP_LABEL
    } else if run.trigger == Trigger::MANUAL {
        automations::OPS_TRIGGER_MANUAL_LABEL
    } else {
        common::MODULE_TERMINAL_LABEL
    };
    t(cx, message, &[])
}

fn halt(stop: &Stop, cx: &App) {
    let (call, what) = match stop {
        Stop::Op(id) => return oplog::cancel(id, cx),
        Stop::Run(id) => (
            client::call(SCRIPT_RUNS_SERVICE_STOP, (IdArgs { id: id.clone() },), cx),
            "cannot stop the run",
        ),
        Stop::Decline(id) => (
            client::call(
                SCRIPT_RUNS_SERVICE_CONFIRM_DECLINE,
                (IdArgs { id: id.clone() },),
                cx,
            ),
            "cannot decline the run",
        ),
    };
    kira_core::log::fire(call, "scriptRuns", what, cx);
}
