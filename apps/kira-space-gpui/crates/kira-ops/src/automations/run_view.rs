//! The tab of one script run: status, result, command or prompt, live log.

use gpui::{
    AnyElement, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, Subscription, Window,
    div, px,
};
use gpui::{App, Div};
use kira_core::clock::Clock;
use kira_core::log::fire;
use kira_core::slices::SliceWindow;
use kira_core::text::t;
use kira_i18n::messages::catalog::{automations as msg, common};
use kira_query::client;
use kira_ui::ScrollThumbs as _;
use kira_ui::controls::{ButtonSize, ButtonVariant, action_button, badge, disclosure, empty_state};
use kira_ui::icon::icon;
use kira_ui::mark::{mark, text};
use kira_ui::style::{KiraStyle as _, TextSize};
use kira_ui::timer::Interval;
use kira_ui::tokens::{colours, lengths};
use kira_wire::bridge as b;
use kira_wire::model::TabRecord;
use kira_wire::prompts::ClaimArgs;
use kira_wire::scriptruns::Run as ScriptRun;
use kira_wire::scriptruns::{IdArgs, Run};

use super::data::Automations;
use super::flow::{self, Win};
use super::outcome::RunResult;
use super::run_log::RunLog;
use super::{state_label, state_variant};

pub(crate) struct RunView {
    win: Win,
    run_id: String,
    store: Entity<Automations>,
    /// Made once a run is past waiting; dropped with the view.
    log: Option<Entity<RunLog>>,
    prompt_open: bool,
    tick: Option<Interval>,
    result: Entity<RunResult>,
    _subscriptions: Vec<Subscription>,
}

impl RunView {
    pub(crate) fn new(tab: &TabRecord, win: &SliceWindow, cx: &mut Context<Self>) -> Self {
        let store = Automations::of(cx);
        let subscriptions = vec![cx.observe(&store, |_, _, cx| cx.notify())];
        let result = cx.new(|_| RunResult::new(Win::of(win), store.clone()));
        let run_id = flow::run_state(tab).map(|s| s.run_id).unwrap_or_default();
        kira_core::runs::mark_seen(&run_id, cx);
        Self {
            win: Win::of(win),
            result,
            run_id,
            store,
            log: None,
            prompt_open: false,
            tick: None,
            _subscriptions: subscriptions,
        }
    }

    fn call(&self, method: kira_wire::Method<(IdArgs,), ()>, cx: &mut Context<Self>) {
        let call = client::call(
            method,
            (IdArgs {
                id: self.run_id.clone(),
            },),
            cx,
        );
        fire(call, "automations", "cannot stop or cancel the run", cx);
    }

    /// Opens the schedule confirm of a waiting run.
    fn review(&self, cx: &mut Context<Self>) {
        let args = ClaimArgs {
            id: format!("schedule:{}", self.run_id),
            window_key: self.win.key.clone(),
        };
        let call = client::call(b::PROMPTS_SERVICE_CLAIM, (args,), cx);
        fire(call, "automations", "cannot open the run review", cx);
    }

    fn header(&self, run: &Run, cx: &mut Context<Self>) -> AnyElement {
        let smart = run.kind == "smart";
        let mut title = div().flex().items_center().gap(px(lengths::S_3));
        if smart {
            title = title.child(mark("script-ai-badge", icon("sparkle").size(14.0)));
        }
        title = title.child(
            div()
                .text_scale(TextSize::Lg)
                .child(text(run.script_name.clone())),
        );
        let mut meta = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(lengths::S_4))
            .text_scale(TextSize::Sm)
            .text_color(colours::FG_MUTED.hsla())
            .child(status_mark(run, cx))
            .child(elapsed_mark(div(), run, cx));
        if smart {
            meta = meta.child(text(run.model.clone()));
        }
        if !run.resumed_from.is_empty() {
            meta = meta.child(mark(
                "script-run-resumed-from",
                div().child(text(t(cx, msg::RUN_RESUMED_FROM_LABEL, &[]))),
            ));
        }
        let mut actions = div().flex().items_center().gap(px(lengths::S_2));
        if run.state == "waiting" {
            let (review, decline) = (cx.weak_entity(), cx.weak_entity());
            actions = actions
                .child(
                    action_button("run-review")
                        .label(t(cx, msg::RUN_REVIEW_LABEL, &[]))
                        .variant(ButtonVariant::DialogPrimary)
                        .size(ButtonSize::Kira)
                        .on_press(move |_, cx| {
                            review.update(cx, |this, cx| this.review(cx)).ok();
                        }),
                )
                .child(
                    action_button("run-decline")
                        .label(t(cx, msg::RUN_DECLINE_LABEL, &[]))
                        .variant(ButtonVariant::Dialog)
                        .size(ButtonSize::Kira)
                        .on_press(move |_, cx| {
                            decline
                                .update(cx, |this, cx| {
                                    this.call(b::SCRIPT_RUNS_SERVICE_CONFIRM_DECLINE, cx);
                                })
                                .ok();
                        }),
                );
        }
        if run.state == "running" {
            let stop = cx.weak_entity();
            actions = actions.child(
                action_button("run-stop")
                    .icon("debug-stop")
                    .label(t(cx, common::ACTION_STOP_LABEL, &[]))
                    .variant(ButtonVariant::Toolbar)
                    .size(ButtonSize::Kira)
                    .on_press(move |_, cx| {
                        stop.update(cx, |this, cx| this.call(b::SCRIPT_RUNS_SERVICE_STOP, cx))
                            .ok();
                    }),
            );
        }
        mark(
            "script-run-header",
            div()
                .flex()
                .flex_none()
                .flex_col()
                .gap(px(lengths::S_2))
                .p(px(lengths::S_4))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(lengths::S_3))
                        .child(title)
                        .child(div().flex_1())
                        .child(actions),
                )
                .child(meta),
        )
        .into_any_element()
    }
}

/// A command or prompt, selectable as code.
fn code(body: String) -> gpui::Div {
    div()
        .flex_none()
        .p(px(lengths::S_3))
        .bg(colours::SELECT.hsla())
        .font_family("monospace")
        .text_scale(TextSize::Sm)
        .child(text(body))
}

impl Render for RunView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let store = self.store.read(cx);
        let found = store.runs().iter().find(|r| r.id == self.run_id).cloned();
        let listed = store.listed();
        let Some(run) = found else {
            self.tick = None;
            let state = if listed {
                empty_state(t(cx, msg::RUN_MISSING_EMPTY_HINT, &[]))
            } else {
                empty_state(t(cx, common::STATE_LOADING_LOADING, &[]))
            };
            return mark(
                "script-run-view",
                div()
                    .size_full()
                    .child(mark("script-run-missing", div().child(state.fill(true)))),
            )
            .into_any_element();
        };
        let live = kira_core::runs::is_live(&run);
        if (run.state == "running") != self.tick.is_some() {
            self.tick = (run.state == "running")
                .then(|| Interval::new(std::time::Duration::from_secs(1), cx, |_, cx| cx.notify()));
        }
        let smart = run.kind == "smart";
        let mut body = div()
            .id("script-run-body")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .gap(px(lengths::S_3))
            .px(px(lengths::S_4))
            .pb(px(lengths::S_4))
            .overflow_y_scroll();
        if !live {
            self.result.update(cx, |result, cx| result.show(&run, cx));
            body = body.child(self.result.clone());
        }
        if smart {
            let weak = cx.weak_entity();
            body = body.child(mark(
                "script-run-prompt",
                disclosure("script-run-prompt-toggle")
                    .label(t(cx, msg::RUN_PROMPT_SENT_LABEL, &[]))
                    .meta(true)
                    .open(self.prompt_open)
                    .on_toggle(move |open, _, cx| {
                        weak.update(cx, |this, cx| {
                            this.prompt_open = open;
                            cx.notify();
                        })
                        .ok();
                    })
                    .child(code(run.prompt.clone())),
            ));
        } else {
            body = body.child(mark("script-run-command", code(run.command.clone())));
        }
        if run.state != "waiting" && run.state != "skipped" {
            let id = run.id.clone();
            let log = self
                .log
                .get_or_insert_with(|| cx.new(|cx| RunLog::new(id, cx)))
                .clone();
            body = body.child(log);
        }
        mark(
            "script-run-view",
            div()
                .size_full()
                .flex()
                .flex_col()
                .min_h_0()
                .child(self.header(&run, cx))
                .child(body.thumbs()),
        )
        .into_any_element()
    }
}

/// The badge of a run's state.
pub(super) fn status_mark(run: &ScriptRun, cx: &App) -> impl IntoElement + use<> {
    mark(
        "run-status",
        badge("run-status-badge")
            .variant(state_variant(&run.state))
            .label(t(cx, state_label(&run.state), &[])),
    )
}

/// How long the run has taken, in `base`.
pub(super) fn elapsed_mark(base: Div, run: &ScriptRun, cx: &App) -> impl IntoElement + use<> {
    let elapsed = kira_core::runs::elapsed_text(run, Clock::now(cx).as_millisecond());
    mark("run-elapsed", base.child(text(elapsed)))
}
