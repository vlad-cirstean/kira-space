//! The tab of one script run: status, result, command or prompt, live log.

use gpui::{
    AnyElement, AppContext as _, ClipboardItem, Context, Entity, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _,
    Subscription, Window, div, px,
};
use kira_core::announce::announce;
use kira_core::clock::Clock;
use kira_core::slices::SliceWindow;
use kira_core::tabs::repo::TerminalLaunch;
use kira_core::text::t;
use kira_i18n::format;
use kira_i18n::messages::catalog::{automations as msg, common};
use kira_query::client;
use kira_query::error::error_text;
use kira_ui::controls::{
    AlertVariant, ButtonSize, ButtonVariant, action_button, alert, badge, disclosure, empty_state,
};
use kira_ui::icon::icon;
use kira_ui::mark::{mark, text};
use kira_ui::overlay::tooltip_card;
use kira_ui::style::{KiraStyle as _, TextSize};
use kira_ui::timer::Interval;
use kira_ui::tokens::{colours, lengths};
use kira_wire::agentsvc;
use kira_wire::bridge as b;
use kira_wire::model::TabRecord;
use kira_wire::prompts::ClaimArgs;
use kira_wire::scriptruns::{IdArgs, ResumeCommandArgs, Run};

use super::data::Automations;
use super::dialogs::RunRequest;
use super::flow::{self, TabKey, Win};
use super::run_log::RunLog;
use super::{run_report, state_label, state_variant};

pub(crate) struct RunView {
    win: Win,
    run_id: String,
    store: Entity<Automations>,
    /// Made once a smart run is past waiting; dropped with the view.
    log: Option<Entity<RunLog>>,
    prompt_open: bool,
    /// The run's provider, once asked.
    product: Option<(String, String)>,
    /// The last Continue, Run again or Resume refusal.
    continue_error: Option<String>,
    rerun_error: Option<String>,
    resume_error: Option<String>,
    resuming: bool,
    tick: Option<Interval>,
    _subscriptions: Vec<Subscription>,
}

impl RunView {
    pub(crate) fn new(tab: &TabRecord, win: &SliceWindow, cx: &mut Context<Self>) -> Self {
        let store = Automations::of(cx);
        let subscriptions = vec![cx.observe(&store, |_, _, cx| cx.notify())];
        Self {
            win: Win::of(win),
            run_id: flow::run_state(tab).map(|s| s.run_id).unwrap_or_default(),
            store,
            log: None,
            prompt_open: false,
            product: None,
            continue_error: None,
            rerun_error: None,
            resume_error: None,
            resuming: false,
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
        cx.spawn(async move |_, _| call.wait().await.ok()).detach();
    }

    /// Opens the schedule confirm of a waiting run.
    fn review(&self, cx: &mut Context<Self>) {
        let args = ClaimArgs {
            id: format!("schedule:{}", self.run_id),
            window_key: self.win.key.clone(),
        };
        let call = client::call(b::PROMPTS_SERVICE_CLAIM, (args,), cx);
        cx.spawn(async move |_, _| call.wait().await.ok()).detach();
    }

    /// Continues the run's agent session in a terminal.
    fn resume_in_terminal(&mut self, run: &Run, cx: &mut Context<Self>) {
        self.continue_error = None;
        let args = ResumeCommandArgs {
            run_id: run.id.clone(),
        };
        let call = client::call(b::SCRIPT_RUNS_SERVICE_RESUME_COMMAND, (args,), cx);
        let label = self
            .product
            .as_ref()
            .filter(|(of, _)| *of == run.provider)
            .map_or_else(
                || t(cx, common::ORIGIN_AGENT_LABEL, &[]),
                |(_, label)| label.clone(),
            );
        let (win, cwd) = (self.win.clone(), run.cwd.clone());
        cx.spawn(async move |this, cx| {
            let resumed = call.wait().await;
            this.update(cx, |this, cx| {
                match resumed {
                    Ok(resumed) => {
                        let launch = TerminalLaunch {
                            command: resumed.command,
                            label,
                            color: Some("none".into()),
                            kind: Some("agent".into()),
                            launch_token: resumed.token,
                            ..TerminalLaunch::default()
                        };
                        flow::open_terminal(&win, cwd, launch, cx);
                    }
                    Err(error) => this.continue_error = Some(error_text(&error)),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Run again, with the run's non-secret parameters.
    fn rerun(&mut self, run: &Run, cx: &mut Context<Self>) {
        self.rerun_error = None;
        let Some(script) = self.store.read(cx).script(&run.script_id, cx).cloned() else {
            self.rerun_error = Some(t(cx, msg::SCRIPT_GONE_ERROR, &[]));
            cx.notify();
            return;
        };
        let mut request = RunRequest {
            task_id: run.task_id.clone(),
            branch_id: if run.task_id.is_empty() {
                String::new()
            } else {
                run.branch_id.clone()
            },
            ..RunRequest::script(&script.id)
        };
        for param in script.params.iter().filter(|p| !p.secret) {
            let Some(was) = run.params.iter().find(|p| p.name == param.name) else {
                continue;
            };
            let values = if param.r#type == "multiselect" {
                was.value.split('\n').map(str::to_owned).collect()
            } else if was.value.is_empty() {
                Vec::new()
            } else {
                vec![was.value.clone()]
            };
            request.prefill.insert(param.name.clone(), values);
        }
        let task = flow::run_script(&self.win, &script, request, cx);
        cx.spawn(async move |this, cx| {
            if let Err(error) = task.await {
                this.update(cx, |this, cx| {
                    this.rerun_error = Some(error);
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
    }

    /// Resumes an interrupted smart run and shows the new run.
    fn resume_run(&mut self, run: &Run, cx: &mut Context<Self>) {
        self.resume_error = None;
        self.resuming = true;
        cx.notify();
        let call = client::call(
            b::SCRIPT_RUNS_SERVICE_RESUME,
            (IdArgs { id: run.id.clone() },),
            cx,
        );
        let (key, label) = (TabKey::of(run), run.script_name.clone());
        cx.spawn(async move |this, cx| {
            let started = call.wait().await;
            this.update(cx, |this, cx| {
                this.resuming = false;
                match started {
                    Ok(started) if !started.run_id.is_empty() => {
                        flow::open_run(&this.win, &key, &started.run_id, &label, cx);
                    }
                    Ok(_) => {}
                    Err(error) => this.resume_error = Some(error_text(&error)),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// The provider's product name, asked once per provider.
    fn want_product(&mut self, provider: &str, cx: &mut Context<Self>) {
        if provider.is_empty() || self.product.as_ref().is_some_and(|(of, _)| of == provider) {
            return;
        }
        let provider = provider.to_owned();
        self.product = Some((provider.clone(), t(cx, common::ORIGIN_AGENT_LABEL, &[])));
        let call = client::call(b::AGENT_SERVICE_INFO_FOR, (provider.clone(),), cx);
        cx.spawn(async move |this, cx| {
            let info: Result<agentsvc::Info, _> = call.wait().await;
            let Ok(info) = info else { return };
            this.update(cx, |this, cx| {
                this.product = Some((provider, info.product_label));
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn header(&self, run: &Run, cx: &mut Context<Self>) -> AnyElement {
        let smart = run.kind == "smart";
        let mut title = div().flex().items_center().gap(px(lengths::S_3));
        if smart {
            title = title.child(mark("smart-badge", icon("sparkle").size(14.0)));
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
            .child(
                mark(
                    "run-status",
                    badge("run-status-badge")
                        .variant(state_variant(&run.state))
                        .label(t(cx, state_label(&run.state), &[])),
                )
                .data("state", run.state.clone()),
            )
            .child(mark(
                "run-elapsed",
                div().child(text(kira_core::runs::elapsed_text(
                    run,
                    Clock::now(cx).as_millisecond(),
                ))),
            ));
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

    fn outcome(&mut self, run: &Run, cx: &mut Context<Self>) -> AnyElement {
        let muted = |line: String| div().text_color(colours::FG_MUTED.hsla()).child(text(line));
        let out = run.outcome.as_ref();
        let reason = out
            .map(|o| o.reason.clone())
            .filter(|r| !r.is_empty())
            .unwrap_or_else(|| t(cx, msg::RUN_OUTCOME_NONE_EMPTY_HINT, &[]));
        let mut block = div()
            .flex()
            .flex_col()
            .gap(px(lengths::S_2))
            .text_scale(TextSize::Sm)
            .child(mark("run-outcome-reason", div().child(text(reason))));
        if let Some(out) = out {
            if !out.summary.is_empty() {
                block = block.child(mark(
                    "run-outcome-summary",
                    div().child(text(out.summary.clone())),
                ));
            }
            if let Some(usd) = out.cost_usd {
                let cost = format::currency(Clock::locale(cx), usd);
                let line = t(cx, common::COST_LABEL, &[("value", cost.into())]);
                block = block.child(mark("run-outcome-cost", muted(line)));
            }
            if !out.permission_denials.is_empty() {
                let tools = out.permission_denials.join(", ");
                let line = t(
                    cx,
                    msg::RUN_OUTCOME_DENIED_LABEL,
                    &[("tools", tools.into())],
                );
                block = block.child(mark("run-outcome-denials", muted(line)));
            }
            if let Some(code) = out.exit_code {
                let line = t(
                    cx,
                    msg::RUN_OUTCOME_EXIT_CODE_LABEL,
                    &[("code", code.into())],
                );
                block = block.child(mark("run-outcome-exit", muted(line)));
            }
            for (testid, body) in [
                ("run-outcome-error", &out.last_error),
                ("run-outcome-tail", &out.output_tail),
            ] {
                if !body.is_empty() {
                    block = block.child(mark(
                        testid,
                        div()
                            .font_family("monospace")
                            .text_color(colours::ERROR.hsla())
                            .child(text(body.clone())),
                    ));
                }
            }
        }
        if let Some(error) = self.resume_error.clone() {
            block = block.child(mark(
                "run-resume-error",
                alert(AlertVariant::Error).child(text(error)),
            ));
        }
        let mut buttons = div().flex().gap(px(lengths::S_2));
        let report = run.clone();
        buttons = buttons.child(
            action_button("run-copy")
                .icon("copy")
                .label(t(cx, common::COPY_FOR_AGENT_LABEL, &[]))
                .variant(ButtonVariant::Toolbar)
                .size(ButtonSize::Kira)
                .on_press(move |_, cx| {
                    let body = run_report(&report, "", cx);
                    cx.write_to_clipboard(ClipboardItem::new_string(body));
                    announce(t(cx, msg::RUN_REPORT_COPIED_ANNOUNCE, &[]), cx);
                }),
        );
        if run.resumable {
            let (weak, run) = (cx.weak_entity(), run.clone());
            buttons = buttons.child(
                action_button("run-resume")
                    .icon("debug-continue")
                    .label(t(cx, common::ACTION_RESUME_LABEL, &[]))
                    .variant(ButtonVariant::Toolbar)
                    .size(ButtonSize::Kira)
                    .pending(self.resuming)
                    .tooltip(tooltip_card(t(cx, msg::RUN_RESUME_TOOLTIP, &[])))
                    .on_press(move |_, cx| {
                        weak.update(cx, |this, cx| this.resume_run(&run, cx)).ok();
                    }),
            );
        }
        if !run.script_id.is_empty() {
            let (weak, run) = (cx.weak_entity(), run.clone());
            buttons = buttons.child(
                action_button("run-again")
                    .icon("refresh")
                    .label(t(cx, msg::RUN_AGAIN_LABEL, &[]))
                    .variant(ButtonVariant::Toolbar)
                    .size(ButtonSize::Kira)
                    .on_press(move |_, cx| {
                        weak.update(cx, |this, cx| this.rerun(&run, cx)).ok();
                    }),
            );
        }
        mark("run-outcome", block.child(buttons)).into_any_element()
    }

    fn result(&mut self, run: &Run, cx: &mut Context<Self>) -> AnyElement {
        let mut out = div()
            .flex()
            .flex_none()
            .flex_col()
            .gap(px(lengths::S_2))
            .child(self.outcome(run, cx));
        let can_continue =
            !run.session_id.is_empty() && (run.state == "blocked" || run.state == "failed");
        if can_continue {
            let (weak, run) = (cx.weak_entity(), run.clone());
            out = out.child(
                div().flex().child(
                    action_button("run-continue")
                        .label(t(cx, msg::RUN_CONTINUE_LABEL, &[]))
                        .variant(ButtonVariant::Dialog)
                        .size(ButtonSize::Kira)
                        .on_press(move |_, cx| {
                            weak.update(cx, |this, cx| this.resume_in_terminal(&run, cx))
                                .ok();
                        }),
                ),
            );
        }
        for error in [&self.continue_error, &self.rerun_error]
            .into_iter()
            .flatten()
        {
            out = out.child(alert(AlertVariant::Error).child(text(error.clone())));
        }
        mark("script-run-result", out).into_any_element()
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
        self.want_product(&run.provider, cx);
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
            body = body.child(self.result(&run, cx));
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
        if smart && run.state != "waiting" && run.state != "skipped" {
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
                .child(body),
        )
        .into_any_element()
    }
}
