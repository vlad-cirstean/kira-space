//! The panel's runs that are running or wait; finished ones are in the Operations panel.

use super::strip::smart_badge;
use gpui_component::h_flex;
use gpui_component::v_flex;
use kira_ui::ScrollThumbs as _;
use kira_ui::controls::{Press, focus_for, pressable};
use kira_ui::controls::{muted, muted_sm};
use kira_ui::layout::{grow, row};
use kira_ui::scale::RUNS_MAX_SHARE;
use kira_ui::scale::Space;
use kira_ui::style::FocusRing as _;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, div, relative,
};
use kira_core::clock::Clock;
use kira_core::persisted::Persisted;
use kira_core::text::t;
use kira_i18n::messages::catalog::{automations as msg, common};
use kira_query::client;
use kira_ui::controls::{
    ButtonSize, ButtonVariant, action_button, badge, disclosure, inline_state,
};
use kira_ui::mark::{mark, text};
use kira_ui::style::KiraStyle as _;
use kira_ui::timer::Interval;
use kira_wire::bridge as b;
use kira_wire::scriptruns::{IdArgs, Run};

use super::data::Automations;
use super::flow::{self, TabKey, Win};
use super::{elapsed_text, run_trigger_note, state_label, state_variant};

const OPEN_KEY: &str = "kira.automations.runsOpen";

pub(crate) struct LiveRuns {
    win: Win,
    store: Entity<Automations>,
    open: bool,
    tick: Option<Interval>,
    _watch: Subscription,
}

impl LiveRuns {
    pub(crate) fn new(win: Win, cx: &mut Context<Self>) -> Self {
        let store = Automations::of(cx);
        let watch = cx.observe(&store, |_, _, cx| cx.notify());
        Self {
            win,
            store,
            open: Persisted::read(OPEN_KEY, cx).unwrap_or(true),
            tick: None,
            _watch: watch,
        }
    }

    /// A smart or headless run has its own tab; a terminal run focuses its terminal.
    fn show(&self, run: &Run, cx: &mut Context<Self>) {
        if run.kind == "smart" || run.terminal_id.is_empty() {
            flow::open_run(&self.win, &TabKey::of(run), &run.id, &run.script_name, cx);
            return;
        }
        let shown = self
            .win
            .tabs
            .read(cx)
            .tabs()
            .iter()
            .any(|t| t.id == run.terminal_id);
        if shown {
            self.win.show_automations(cx);
            self.win
                .tabs
                .update(cx, |tabs, cx| tabs.activate(&run.terminal_id, cx));
        }
    }

    fn row(&self, run: &Run, now: i64, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let mut name = row(Space::S2)
            .items_stretch()
            .flex_1()
            .min_w_0()
            .child(div().truncate().child(text(run.script_name.clone())));
        if let Some(note) = run_trigger_note(run, cx) {
            name = name.child(mark("run-trigger", muted(format!("· {note}"))));
        }
        let mut title = row(Space::S2).child(
            badge("run-status-badge")
                .variant(state_variant(&run.state))
                .label(t(cx, state_label(&run.state), &[])),
        );
        if run.kind == "smart" {
            title = title.child(smart_badge());
        }
        let (weak, shown) = (cx.weak_entity(), run.clone());
        let id = gpui::SharedString::from(format!("run-row-{}", run.id));
        let stop = focus_for(&id, window, cx);
        let press: Press = Rc::new(move |_, cx| {
            weak.update(cx, |this, cx| this.show(&shown, cx)).ok();
        });
        let line = pressable(id, &stop, false, Some(press))
            .focus_ring()
            .flex()
            .items_center()
            .gap_by(Space::S2)
            .flex_1()
            .min_w_0()
            .child(title)
            .child(name)
            .child(mark("run-elapsed", muted_sm(elapsed_text(run, now))));
        let mut row = row(Space::S2)
            .pad_x(Space::S3)
            .pad_y(Space::S1)
            .child(mark("run-open", line).role(gpui::Role::Button, run.script_name.clone()));
        if run.state == "running" {
            let id = run.id.clone();
            row = row.child(
                action_button("run-stop")
                    .icon("debug-stop")
                    .label(t(cx, common::ACTION_STOP_LABEL, &[]))
                    .focus_key(format!("run-stop:{}", run.id))
                    .variant(ButtonVariant::Toolbar)
                    .size(ButtonSize::Kira)
                    .on_press(move |_, cx| {
                        let call = client::call(
                            b::SCRIPT_RUNS_SERVICE_STOP,
                            (IdArgs { id: id.clone() },),
                            cx,
                        );
                        kira_core::log::fire(call, "automations", "cannot stop the run", cx);
                    }),
            );
        }
        mark("run-row", row)
            .data("run-state", run.state.clone())
            .into_any_element()
    }
}

impl Render for LiveRuns {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let rows: Vec<Run> = self
            .store
            .read(cx)
            .runs()
            .iter()
            .filter(|r| r.state == "running" || r.state == "waiting")
            .cloned()
            .collect();
        let running = rows.iter().any(|r| r.state == "running");
        if running != self.tick.is_some() {
            self.tick =
                running.then(|| Interval::new(Duration::from_secs(1), cx, |_, cx| cx.notify()));
        }
        let now = Clock::now(cx).as_millisecond();
        let label = t(cx, common::STATE_RUNNING_STATUS, &[]);
        let count = div().text_right().child(text(rows.len().to_string()));
        let weak = cx.weak_entity();
        let header = disclosure("runs-toggle")
            .label(label)
            .heading()
            .aside(count)
            .open(self.open)
            .on_toggle(move |open, _, cx| {
                weak.update(cx, |this, cx| {
                    this.open = open;
                    Persisted::write(OPEN_KEY, &open, cx).ok();
                    cx.notify();
                })
                .ok();
            });
        let mut section = v_flex()
            .flex_none()
            .max_h(relative(RUNS_MAX_SHARE))
            .child(header);
        if !self.open {
            return mark("runs-section", section);
        }
        let mut body = v_flex().id("runs-list").min_h_0().overflow_y_scroll();
        if rows.is_empty() {
            let layout = self.win.layout.clone();
            body = body
                .child(mark(
                    "runs-empty",
                    div().child(
                        inline_state(kira_ui::controls::InlineKind::Empty)
                            .child(grow().child(text(t(cx, msg::RUNS_NONE_EMPTY_HINT, &[])))),
                    ),
                ))
                .child(
                    h_flex()
                        .items_stretch()
                        .pad_x(Space::S3)
                        .pb(Space::S3.px())
                        .child(
                            action_button("runs-show-history")
                                .icon("history")
                                .label(t(cx, msg::RUNS_SHOW_HISTORY_LABEL, &[]))
                                .variant(ButtonVariant::Toolbar)
                                .size(ButtonSize::Kira)
                                .on_press(move |_, cx| {
                                    layout
                                        .update(cx, |layout, cx| layout.show_operations_panel(cx));
                                }),
                        ),
                );
        } else {
            for run in &rows {
                body = body.child(self.row(run, now, window, cx));
            }
        }
        section = section.child(body.thumbs());
        mark("runs-section", section)
    }
}
