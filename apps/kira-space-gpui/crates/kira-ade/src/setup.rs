//! A branch's worktree setup: the prepare script's state, its log while it runs or failed, and Retry.

use std::time::Duration;

use gpui::{
    AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, Styled as _,
    Subscription, Task, Window, div, px,
};
use kira_core::behaviour::action::AsyncAction;
use kira_core::behaviour::log_tail::{LogTail, TailChunk};
use kira_core::clock::Clock;
use kira_core::text::t;
use kira_i18n::messages::catalog::{common, docker, space};
use kira_i18n::{Arg, Translator, format};
use kira_query::client;
use kira_query::error::error_text;
use kira_query::hub;
use kira_ui::controls::{
    AlertVariant, ButtonSize, ButtonVariant, ScriptState, action_button, alert, script_progress,
};
use kira_ui::log::log_lines;
use kira_ui::tokens::colours;
use kira_ui::{mark, text};
use kira_wire::adewire::{BranchArgs, LogChunk, ReadLogArgs};
use kira_wire::bridge;
use kira_wire::channels::ADETASK_LOG;

use crate::plan::PlanView;

/// What the board says about one setup.
#[derive(Clone, PartialEq)]
pub(crate) struct SetupFacts {
    pub(crate) state: String,
    pub(crate) started_at: i64,
    pub(crate) finished_at: Option<i64>,
    pub(crate) note: String,
    /// Repo label and branch name.
    pub(crate) subject: String,
    pub(crate) timeout: String,
}

pub(crate) struct Setup {
    branch_id: String,
    facts: SetupFacts,
    log: LogTail,
    follow: bool,
    retry: AsyncAction,
    _push: Subscription,
    _tick: Task<()>,
}

fn tail(chunks: Vec<LogChunk>) -> Vec<TailChunk> {
    chunks
        .into_iter()
        .map(|chunk| {
            let lower = chunk.text.to_ascii_lowercase();
            let exit = lower.split("exit code ").skip(1);
            let failed = exit
                .into_iter()
                .any(|rest| rest.starts_with(|c: char| ('1'..='9').contains(&c)));
            TailChunk {
                seq: chunk.seq,
                stream: if failed {
                    "stderr".to_string()
                } else {
                    chunk.stream
                },
                text: chunk.text,
            }
        })
        .collect()
}

impl Setup {
    pub(crate) fn new(branch_id: String, facts: SetupFacts, cx: &mut Context<Self>) -> Self {
        let weak = cx.weak_entity();
        let watched = branch_id.clone();
        let push = hub::subscribe(ADETASK_LOG, cx, move |push, cx| {
            let Ok(event) = push.payload else { return };
            if event.kind != "setup" || event.id != watched {
                return;
            }
            weak.update(cx, |this: &mut Self, cx| {
                if this.log.pushed(tail(event.chunks)) {
                    cx.notify();
                }
            })
            .ok();
        });
        let args = ReadLogArgs {
            kind: "setup".to_string(),
            id: branch_id.clone(),
            after_seq: 0,
        };
        let call = client::call(bridge::ADE_TASK_SERVICE_READ_LOG, (args,), cx);
        cx.spawn(async move |this, cx| {
            let read = call.wait().await;
            this.update(cx, |this: &mut Self, cx| {
                this.log.loaded(match read {
                    Ok(page) => Ok((tail(page.chunks), page.truncated)),
                    Err(error) => Err(error_text(&error)),
                });
                cx.notify();
            })
            .ok();
        })
        .detach();
        // The elapsed time counts up while the script runs.
        let tick = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let running = this.update(cx, |this: &mut Self, cx| {
                    let running = this.facts.state == "running";
                    if running {
                        cx.notify();
                    }
                    running
                });
                if !matches!(running, Ok(true)) {
                    break;
                }
            }
        });
        Self {
            branch_id,
            facts,
            log: LogTail::default(),
            follow: true,
            retry: AsyncAction::default(),
            _push: push,
            _tick: tick,
        }
    }

    fn retry(&mut self, cx: &mut Context<Self>) {
        let args = BranchArgs {
            branch_id: self.branch_id.clone(),
        };
        self.retry.run(
            cx,
            |this: &mut Self| &mut this.retry,
            move |cx| client::call(bridge::ADE_TASK_SERVICE_RETRY_SETUP, (args,), cx).wait(),
            |(), _, _| {},
        );
        cx.notify();
    }

    fn elapsed(&self, cx: &Context<Self>) -> String {
        let running = self.facts.state == "running";
        let end = match self.facts.finished_at {
            _ if running => Clock::now(cx).as_millisecond(),
            Some(at) => at,
            None => return String::new(),
        };
        let translator = Translator::new(Clock::locale(cx).clone());
        let spent = (end - self.facts.started_at) as f64;
        let elapsed = format::compact_duration(&translator, spent, false);
        if running && !self.facts.timeout.is_empty() {
            return t(
                cx,
                common::OF_TOTAL_LABEL,
                &[
                    ("value", Arg::Text(elapsed)),
                    ("total", Arg::Text(self.facts.timeout.clone())),
                ],
            );
        }
        elapsed
    }
}

impl Render for Setup {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (state, title) = match self.facts.state.as_str() {
            "failed" => (ScriptState::Failed, space::ADE_BOARD_SETUP_FAILED_TITLE),
            "ready" => (ScriptState::Ready, space::ADE_BOARD_SETUP_READY_TITLE),
            _ => (ScriptState::Running, space::ADE_BOARD_SETUP_RUNNING_TITLE),
        };
        let title = t(
            cx,
            common::DOT_PAIR_LABEL,
            &[
                ("first", Arg::Text(t(cx, title, &[]))),
                ("second", Arg::Text(self.facts.subject.clone())),
            ],
        );
        let running = t(cx, common::STATE_RUNNING_STATUS, &[]);
        let weak = cx.weak_entity();
        let mut log = log_lines(
            "ade-run-log",
            self.log.lines(),
            t(cx, common::NO_OUTPUT_EMPTY_HINT, &[]),
            t(cx, docker::LOGS_JUMP_TO_LATEST_LABEL, &[]),
        )
        .wrap(true)
        .follow(self.follow)
        .on_follow_change(move |follow, _, cx| {
            weak.update(cx, |this: &mut Self, cx| {
                this.follow = follow;
                cx.notify();
            })
            .ok();
        });
        if let Some(error) = self.log.error() {
            log = log.error(error.to_string());
        }
        if self.log.truncated() {
            log = log.truncated(t(cx, common::COPY_LOG_TRUNCATED_NOTICE, &[]));
        }
        let mut block = script_progress(state, title, running)
            .elapsed(self.elapsed(cx))
            .note(self.facts.note.clone());
        if state == ScriptState::Failed {
            let weak = cx.weak_entity();
            block = block.action(
                action_button("ade-setup-retry")
                    .variant(ButtonVariant::Toolbar)
                    .size(ButtonSize::Kira)
                    .icon("refresh")
                    .label(t(cx, space::ADE_SETUP_RETRY_LABEL, &[]))
                    .pending(self.retry.pending())
                    .on_press(move |_, cx| {
                        weak.update(cx, |this: &mut Self, cx| this.retry(cx)).ok();
                    }),
            );
        }
        if state != ScriptState::Ready {
            block = block.child(div().flex().flex_col().h(px(160.)).child(log));
        }
        let error = self.retry.error().map(|error| {
            mark(
                "ade-setup-error",
                alert(AlertVariant::Error).child(text(error.to_string())),
            )
        });
        let progress = div().flex().flex_col().gap_1().child(block).children(error);
        let heading = div().text_color(colours::FG_MUTED.hsla()).child(text(t(
            cx,
            space::ADE_SETUP_TITLE_LABEL,
            &[],
        )));
        let body =
            div().flex().flex_col().gap_0p5().child(heading).child(
                mark("ade-setup-progress", progress).data("branch-id", self.branch_id.clone()),
            );
        mark("ade-worktree-setup", body)
    }
}

impl PlanView {
    /// Keeps one setup block per branch of the task whose setup is not ready.
    pub(crate) fn ensure_setups(&mut self, task_id: &str, cx: &mut Context<Self>) {
        let Some(board) = self.board(cx) else { return };
        let repos = self.repos(cx);
        let mut wanted = Vec::new();
        for branch in board.branches.iter().filter(|b| b.task_id == task_id) {
            let Some(setup) = branch.setup.as_ref().filter(|s| s.state != "ready") else {
                continue;
            };
            let label = self
                .branch_facts(&branch.id, cx)
                .map_or_else(String::new, |(_, _, repo)| repo);
            let timeout = repos
                .iter()
                .find(|repo| repo.code_repo_id == branch.code_repo_id)
                .map_or_else(String::new, |repo| repo.prepare_timeout.clone());
            let facts = SetupFacts {
                state: setup.state.clone(),
                started_at: setup.started_at,
                finished_at: setup.finished_at,
                note: setup.note.clone(),
                subject: format!("{label} {}", branch.name),
                timeout,
            };
            wanted.push((branch.id.clone(), facts));
        }
        let mut kept = std::mem::take(&mut self.panel.setups);
        for (id, facts) in wanted {
            // A retry restarts the log, so a new start takes a new block.
            let same = kept
                .remove(&id)
                .filter(|view| view.read(cx).facts.started_at == facts.started_at);
            let view: Entity<Setup> = match same {
                Some(view) => {
                    view.update(cx, |this, cx| {
                        if this.facts != facts {
                            this.facts = facts;
                            cx.notify();
                        }
                    });
                    view
                }
                None => {
                    let branch = id.clone();
                    cx.new(|cx| Setup::new(branch, facts, cx))
                }
            };
            self.panel.setups.insert(id, view);
        }
    }
}
