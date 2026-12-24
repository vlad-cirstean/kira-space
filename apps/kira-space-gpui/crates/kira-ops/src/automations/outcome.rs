//! How a finished run ended, and what can be done with it: copy, resume, run again, continue.

use gpui::{
    AnyElement, ClipboardItem, Context, Entity, IntoElement, ParentElement as _, Render,
    Styled as _, Window, div, px,
};
use kira_core::announce::announce;
use kira_core::clock::Clock;
use kira_core::tabs::repo::TerminalLaunch;
use kira_core::text::t;
use kira_i18n::format;
use kira_i18n::messages::catalog::{automations as msg, common};
use kira_query::client;
use kira_query::error::error_text;
use kira_ui::controls::{AlertVariant, ButtonSize, ButtonVariant, action_button, alert};
use kira_ui::mark::{mark, text};
use kira_ui::overlay::tooltip_card;
use kira_ui::style::{KiraStyle as _, TextSize};
use kira_ui::tokens::{colours, lengths};
use kira_wire::agentsvc;
use kira_wire::bridge as b;
use kira_wire::scriptruns::{IdArgs, ResumeCommandArgs, Run};
use kira_wire::scripts::CustomScript;

use super::data::Automations;
use super::dialogs::RunRequest;
use super::flow::{self, TabKey, Win};
use super::run_report;

const TAIL_LINES: usize = 40;

pub(crate) struct RunResult {
    win: Win,
    store: Entity<Automations>,
    run: Option<Run>,
    /// The run's provider, once asked.
    product: Option<(String, String)>,
    /// The last Continue, Run again or Resume refusal.
    continue_error: Option<String>,
    rerun_error: Option<String>,
    resume_error: Option<String>,
    resuming: bool,
    /// The terminal whose last lines Copy for agent adds.
    terminal: Option<String>,
}

impl RunResult {
    pub(crate) fn new(win: Win, store: Entity<Automations>) -> Self {
        Self {
            win,
            store,
            run: None,
            product: None,
            continue_error: None,
            rerun_error: None,
            resume_error: None,
            resuming: false,
            terminal: None,
        }
    }

    pub(crate) fn tailing(mut self, terminal_id: String) -> Self {
        self.terminal = Some(terminal_id);
        self
    }

    /// The run shown; the owner calls it as the run list changes.
    pub(crate) fn show(&mut self, run: &Run, cx: &mut Context<Self>) {
        if self.run.as_ref() != Some(run) {
            self.run = Some(run.clone());
            cx.notify();
        }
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
        let request = rerun_request(&script, run);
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
        let terminal = self.terminal.clone();
        buttons = buttons.child(
            action_button("run-copy")
                .icon("copy")
                .label(t(cx, common::COPY_FOR_AGENT_LABEL, &[]))
                .variant(ButtonVariant::Toolbar)
                .size(ButtonSize::Kira)
                .on_press(move |_, cx| {
                    let tail = terminal
                        .as_deref()
                        .map(|id| kira_terminal::tail_text(id, TAIL_LINES, cx))
                        .unwrap_or_default();
                    let body = run_report(&report, &tail, cx);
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
        self.want_product(&run.provider, cx);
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

impl Render for RunResult {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        match self.run.clone() {
            Some(run) => self.result(&run, cx),
            None => gpui::Empty.into_any_element(),
        }
    }
}

/// The request that runs `script` again with `run`'s non-secret parameters.
pub(super) fn rerun_request(script: &CustomScript, run: &Run) -> RunRequest {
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
    request
}
