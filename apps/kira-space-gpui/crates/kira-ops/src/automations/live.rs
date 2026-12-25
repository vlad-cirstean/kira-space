//! The panel's runs that are running or wait; finished ones are in the Operations panel.

use kira_ui::ScrollThumbs as _;
use std::time::Duration;

use gpui::{
    AnyElement, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, div, px, relative,
};
use kira_core::clock::Clock;
use kira_core::persisted::Persisted;
use kira_core::text::t;
use kira_i18n::messages::catalog::{automations as msg, common};
use kira_query::client;
use kira_ui::controls::{
    ButtonSize, ButtonVariant, action_button, badge, disclosure, inline_state,
};
use kira_ui::icon::icon;
use kira_ui::mark::{mark, text};
use kira_ui::style::{KiraStyle as _, TextSize};
use kira_ui::timer::Interval;
use kira_ui::tokens::{colours, lengths};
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

    fn row(&self, run: &Run, now: i64, cx: &mut Context<Self>) -> AnyElement {
        let muted = colours::FG_MUTED.hsla();
        let mut name = div()
            .flex()
            .flex_1()
            .min_w_0()
            .gap(px(lengths::S_2))
            .child(div().truncate().child(text(run.script_name.clone())));
        if let Some(note) = run_trigger_note(run, cx) {
            name = name.child(mark(
                "run-trigger",
                div().text_color(muted).child(text(format!("· {note}"))),
            ));
        }
        let mut title = div().flex().items_center().gap(px(lengths::S_2)).child(
            badge("run-status-badge")
                .variant(state_variant(&run.state))
                .label(t(cx, state_label(&run.state), &[])),
        );
        if run.kind == "smart" {
            title = title.child(mark("script-ai-badge", icon("sparkle").size(12.0)));
        }
        let (weak, shown) = (cx.weak_entity(), run.clone());
        let line = div()
            .id(gpui::SharedString::from(format!("run-row-{}", run.id)))
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap(px(lengths::S_2))
            .on_click(move |_, _, cx| {
                weak.update(cx, |this, cx| this.show(&shown, cx)).ok();
            })
            .child(title)
            .child(name)
            .child(mark(
                "run-elapsed",
                div()
                    .text_scale(TextSize::Sm)
                    .text_color(muted)
                    .child(text(elapsed_text(run, now))),
            ));
        let mut row = div()
            .flex()
            .items_center()
            .gap(px(lengths::S_2))
            .px(px(lengths::S_3))
            .py(px(lengths::S_1))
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
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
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
        let count = div()
            .text_right()
            .text_color(colours::FG_SUBTLE.hsla())
            .child(text(rows.len().to_string()));
        let weak = cx.weak_entity();
        let header = disclosure("runs-toggle")
            .label(label)
            .meta(true)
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
        let mut section = div()
            .flex()
            .flex_none()
            .flex_col()
            .max_h(relative(0.5))
            .child(header);
        if !self.open {
            return mark("runs-section", section);
        }
        let mut body = div()
            .id("runs-list")
            .flex()
            .flex_col()
            .min_h_0()
            .overflow_y_scroll();
        if rows.is_empty() {
            let layout = self.win.layout.clone();
            body = body
                .child(mark(
                    "runs-empty",
                    div().child(
                        inline_state(kira_ui::controls::InlineKind::Empty).child(
                            div().flex_1().min_w_0().child(text(t(
                                cx,
                                msg::RUNS_NONE_EMPTY_HINT,
                                &[],
                            ))),
                        ),
                    ),
                ))
                .child(
                    div()
                        .px(px(lengths::S_3))
                        .pb(px(lengths::S_3))
                        .flex()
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
                body = body.child(self.row(run, now, cx));
            }
        }
        section = section.child(body.thumbs());
        mark("runs-section", section)
    }
}
