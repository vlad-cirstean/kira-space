//! What Send does for each kind of question, and the turns it waits on.

use kira_core::view::agent_start::{PREPARE_RETRY, is_preparing};
use kira_core::view::toasts::toast_error;
use std::cell::Cell;
use std::rc::Rc;

use gpui::{App, AsyncWindowContext, Context, WeakEntity, Window, WindowId};
use kira_ade_state::dialog::{Kind, NEW_SESSION, Spec, resolved_choice};
use kira_ade_state::turn::{Hook, Outcome, Watch};
use kira_core::terminals::registry::Status;
use kira_core::terminals::store::{Launch, TerminalStore};
use kira_core::text::t;
use kira_core::windows::Done;
use kira_i18n::Arg;
use kira_i18n::messages::catalog::space;
use kira_query::client;
use kira_query::error::error_text;
use kira_wire::adewire::Launch as AgentLaunch;
use kira_wire::adewire::{
    AskArgs, BeginMergeArgs, BranchArgs, RecordMergeArgs, SendArgs, SetBranchBaseArgs,
    StartBranchArgs,
};
use kira_wire::bridge;
use kira_wire::harness::{AgentEvent, EventKind};

use super::PlanView;

type Flow = AsyncWindowContext;

enum Failure {
    /// The worktree's setup still runs.
    Preparing(String),
    Message(String),
}

/// A released window: nothing is left to tell.
fn gone<E>(_: E) -> Failure {
    Failure::Message(String::new())
}

#[derive(Clone)]
pub(super) struct Turn {
    done: Done,
    outcome: Rc<Cell<Option<Outcome>>>,
}

impl Turn {
    async fn ended(self) -> Outcome {
        self.done.clone().await;
        self.outcome.get().unwrap_or(Outcome::Ended)
    }
}

pub(super) struct Waiting {
    watch: Watch,
    turn: Turn,
}

impl PlanView {
    fn arm(&mut self, terminal_id: String, require_submit: bool) -> Turn {
        let turn = Turn {
            done: Done::new(),
            outcome: Rc::default(),
        };
        self.turns.push(Waiting {
            watch: Watch::new(terminal_id, require_submit),
            turn: turn.clone(),
        });
        turn
    }

    /// Forgets a watch whose delivery failed before any turn started.
    fn disarm(&mut self, turn: &Turn) {
        self.turns
            .retain(|w| !Rc::ptr_eq(&w.turn.outcome, &turn.outcome));
    }

    fn settle(&mut self, mut step: impl FnMut(&mut Watch) -> Option<Outcome>) {
        self.turns.retain_mut(|waiting| {
            let Some(outcome) = step(&mut waiting.watch) else {
                return true;
            };
            waiting.turn.outcome.set(Some(outcome));
            waiting.turn.done.finish();
            false
        });
    }

    pub(super) fn turn_event(&mut self, event: &AgentEvent) {
        let hook = if event.event == EventKind::USER_PROMPT_SUBMIT {
            Hook::Submit
        } else if event.event == EventKind::STOP {
            Hook::Stop
        } else if event.event == EventKind::SESSION_END {
            Hook::SessionEnd
        } else {
            return;
        };
        self.settle(|watch| {
            (watch.terminal_id == event.terminal_id)
                .then(|| watch.hook(hook))
                .flatten()
        });
    }

    pub(super) fn turns_live(&mut self, cx: &Context<Self>) {
        if self.turns.is_empty() {
            return;
        }
        let live: Vec<String> = self
            .hooks
            .read(cx)
            .sessions(cx)
            .iter()
            .map(|s| s.terminal_id.clone())
            .collect();
        self.settle(|watch| {
            let found = live.contains(&watch.terminal_id);
            watch.live(found)
        });
    }

    /// Runs `work` for the open dialog, which closes on success and shows a failure.
    fn run_asking<F>(&mut self, window: &mut Window, cx: &mut Context<Self>, work: F)
    where
        F: AsyncFnOnce(WeakEntity<Self>, &mut Flow) -> Result<(), Failure> + 'static,
    {
        let Some(asking) = self.asking.as_mut() else {
            return;
        };
        if asking.pending {
            return;
        }
        asking.pending = true;
        asking.error = None;
        let instance = asking.instance;
        let id = window.window_handle().window_id();
        cx.spawn_in(window, async move |this, cx| {
            let result = work(this.clone(), cx).await;
            this.update(cx, |this, cx| {
                let Some(asking) = this.asking.as_mut().filter(|a| a.instance == instance) else {
                    // Closed while it ran: the failure is still the user's to see.
                    if let Err(Failure::Message(message)) = result
                        && !message.is_empty()
                    {
                        toast_error(id, message, cx);
                    }
                    return;
                };
                asking.pending = false;
                match result {
                    Ok(()) => this.close_asking(cx),
                    Err(Failure::Message(message)) => asking.error = Some(message),
                    Err(Failure::Preparing(_)) => this.retry_after_setup(instance, cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn retry_after_setup(&mut self, instance: u64, cx: &mut Context<Self>) {
        let Some(asking) = self.asking.as_mut() else {
            return;
        };
        asking.waiting_setup = true;
        let timer = cx.background_executor().timer(PREPARE_RETRY);
        let window = self.window;
        cx.spawn(async move |this, cx| {
            timer.await;
            window
                .update(cx, |_, window, cx| {
                    this.update(cx, |this, cx| {
                        if this.asking.as_ref().is_some_and(|a| a.instance == instance) {
                            this.send_asking(window, cx);
                        }
                    })
                    .ok();
                })
                .ok();
        })
        .detach();
    }

    /// Shows `message` under the task's header.
    fn task_error(&mut self, task_id: String, message: String, cx: &mut Context<Self>) {
        self.panel.sessions.set_error(task_id, message);
        cx.notify();
    }

    pub(super) fn send_asking(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let message = self.message_of_asking(cx);
        let Some(asking) = self.asking.as_mut() else {
            return;
        };
        asking.waiting_setup = false;
        let (spec, push, autostash) = (asking.spec.clone(), asking.push, asking.autostash);
        // An unedited rebase prompt is rendered again where it is sent.
        let edited = asking.message.clone().unwrap_or_default();
        match spec.kind {
            Kind::Rebase | Kind::Queue | Kind::ChangeBase { .. } => {
                self.send_rebase(spec, push, autostash, edited, window, cx);
            }
            Kind::Merge { .. } => self.send_merge(spec, push, message, window, cx),
            Kind::Start => self.send_start(spec, edited, window, cx),
            Kind::Archive => self.send_archive(spec, message, window, cx),
        }
    }

    fn send_rebase(
        &mut self,
        spec: Spec,
        push: bool,
        autostash: bool,
        message: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.run_asking(window, cx, async move |_, cx| {
            if spec.kind == (Kind::ChangeBase { draft: true }) {
                let args = SetBranchBaseArgs {
                    branch_id: spec.branch_id,
                    base: spec.onto.unwrap_or_default(),
                };
                cx.update(|_, cx| {
                    client::call(bridge::ADE_TASK_SERVICE_SET_BRANCH_BASE, (args,), cx)
                })
                .map_err(gone)?
                .await
                .map_err(|error| Failure::Message(error_text(&error)))?;
            } else {
                let args = AskArgs {
                    request: spec.kind.request().to_string(),
                    branch_id: spec.branch_id,
                    onto: spec.onto,
                    queue_with: spec.queue_with,
                    push,
                    autostash,
                    message,
                };
                cx.update(|_, cx| {
                    client::call(bridge::ADE_TASK_SERVICE_ASK_ORCHESTRATOR, (args,), cx)
                })
                .map_err(gone)?
                .await
                .map_err(|error| Failure::Message(error_text(&error)))?;
            }
            Ok(())
        });
    }

    fn send_merge(
        &mut self,
        spec: Spec,
        push: bool,
        message: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Kind::Merge { target, .. } = spec.kind else {
            return;
        };
        let Some(first) = spec.targets.first() else {
            return;
        };
        let choice = resolved_choice(&self.sessions(cx), first);
        let branch_id = spec.branch_id;
        let id = window.window_handle().window_id();
        let task_id = self
            .board(cx)
            .and_then(|board| {
                board
                    .branches
                    .iter()
                    .find(|b| b.id == branch_id)
                    .map(|b| b.task_id.clone())
            })
            .unwrap_or_default();
        self.run_asking(window, cx, async move |this, cx| {
            let args = BeginMergeArgs {
                branch_id: branch_id.clone(),
                target: target.clone(),
                push,
            };
            cx.update(|_, cx| client::call(bridge::ADE_TASK_SERVICE_BEGIN_MERGE, (args,), cx))
                .map_err(gone)?
                .await
                .map_err(|error| Failure::Message(error_text(&error)))?;
            match deliver(&this, cx, &branch_id, &choice, message).await {
                Ok(turn) => {
                    this.update(cx, |_, cx| {
                        follow_merge(turn, task_id, branch_id, target, id, cx)
                    })
                    .map_err(gone)?;
                    Ok(())
                }
                Err(failure) => {
                    let args = BranchArgs { branch_id };
                    if let Ok(call) = cx.update(|_, cx| {
                        client::call(bridge::ADE_TASK_SERVICE_END_MERGE, (args,), cx)
                    }) {
                        // The launch's own failure is the one to show.
                        call.await.ok();
                    }
                    Err(failure)
                }
            }
        });
    }

    fn send_start(
        &mut self,
        spec: Spec,
        message: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.run_asking(window, cx, async move |this, cx| {
            deliver(&this, cx, &spec.branch_id, NEW_SESSION, message)
                .await
                .map(|_| ())
        });
    }

    fn send_archive(
        &mut self,
        spec: Spec,
        message: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let sessions = self.sessions(cx);
        let targets: Vec<(String, String)> = spec
            .targets
            .iter()
            .map(|t| (t.branch_id.clone(), resolved_choice(&sessions, t)))
            .collect();
        let task_id = spec.task_id;
        let id = window.window_handle().window_id();
        self.run_asking(window, cx, async move |this, cx| {
            let mut turns = Vec::new();
            let mut failed = None;
            for (branch_id, choice) in &targets {
                match deliver(&this, cx, branch_id, choice, message.clone()).await {
                    Ok(turn) => turns.push(turn),
                    Err(failure) => {
                        failed = Some(failure);
                        break;
                    }
                }
            }
            if let Some(failure) = failed {
                if turns.is_empty() {
                    return Err(failure);
                }
                // Some branches have the prompt already: no retry may send it again.
                let (Failure::Message(error) | Failure::Preparing(error)) = failure;
                this.update(cx, |this, _| {
                    turns.iter().for_each(|turn| this.disarm(turn))
                })
                .map_err(gone)?;
                let (sent, count) = (turns.len(), targets.len());
                this.update(cx, |this, cx| {
                    let line = t(
                        cx,
                        space::ADE_FLOW_ARCHIVE_PARTIAL_ERROR,
                        &[
                            ("sent", crate::text::count(sent)),
                            ("count", crate::text::count(count)),
                            ("error", Arg::Text(error)),
                        ],
                    );
                    toast_error(id, line.clone(), cx);
                    this.task_error(task_id, line, cx);
                })
                .map_err(gone)?;
                return Ok(());
            }
            cx.update(|window, cx| {
                this.update(cx, |_, cx| follow_archive(turns, task_id, window, cx))
            })
            .map_err(gone)?
            .map_err(gone)?;
            Ok(())
        });
    }

    /// Deletes what is at risk instead of asking an agent to save it.
    pub(super) fn delete_anyway(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(spec) = self.asking.as_ref().map(|a| a.spec.clone()) else {
            return;
        };
        let id = window.window_handle().window_id();
        self.close_asking(cx);
        self.run_archive(spec.task_id, &spec.risk, id, cx);
    }
}

/// Records the merge once the agent's turn ends; a session that ends first recorded nothing.
fn follow_merge(
    turn: Turn,
    task_id: String,
    branch_id: String,
    target: String,
    window: WindowId,
    cx: &mut Context<PlanView>,
) {
    cx.spawn(async move |this, cx| {
        let outcome = turn.ended().await;
        let Ok(record) = this.update(cx, |this, cx| {
            if outcome == Outcome::Ended {
                let line = t(cx, space::ADE_FLOW_MERGE_ENDED_ERROR, &[]);
                this.task_error(task_id.clone(), line, cx);
                return None;
            }
            let args = RecordMergeArgs {
                branch_id: branch_id.clone(),
                target,
            };
            let call = client::call(bridge::ADE_TASK_SERVICE_RECORD_MERGE, (args,), cx);
            Some(call)
        }) else {
            return;
        };
        // Awaited: a dropped call is cancelled, and a refusal is the user's to see.
        if let Some(call) = record
            && let Err(error) = call.await
        {
            this.update(cx, |this, cx| {
                // The panel may show another task, so the refusal is a toast too.
                toast_error(window, error_text(&error), cx);
                this.task_error(task_id.clone(), error_text(&error), cx);
            })
            .ok();
        }
        let ended = this.update(cx, |_, cx| {
            let args = BranchArgs { branch_id };
            client::call(bridge::ADE_TASK_SERVICE_END_MERGE, (args,), cx)
        });
        if let Ok(call) = ended {
            call.await.ok();
        }
    })
    .detach();
}

/// Archives once every turn ended and nothing is left at risk.
fn follow_archive(
    turns: Vec<Turn>,
    task_id: String,
    window: &mut Window,
    cx: &mut Context<PlanView>,
) {
    cx.spawn_in(window, async move |this, cx| {
        let mut ended = false;
        for turn in turns {
            ended |= turn.ended().await == Outcome::Ended;
        }
        this.update_in(cx, |this, window, cx| {
            if ended {
                let line = "The session ended before archiving; archive again when ready";
                this.task_error(task_id, line.to_string(), cx);
            } else {
                this.request_archive(task_id, String::new(), false, window, cx);
            }
        })
        .ok();
    })
    .detach();
}

/// Starts the agent terminal a launch describes.
pub(crate) fn open_agent_terminal(launch: &AgentLaunch, window_key: &str, cx: &mut App) {
    let terminal = Launch {
        tab_id: launch.terminal_id.clone(),
        cwd: launch.cwd.clone(),
        cols: 80,
        rows: 24,
        window_key: window_key.to_string(),
        command: launch.command.clone(),
        launch_kind: "agent".to_string(),
        ..Launch::default()
    };
    TerminalStore::shared(cx).update(cx, |store, cx| store.open(terminal, cx));
}

/// Starts the launch's terminal and answers once it runs, or with why it did not.
pub(crate) fn launch_agent_terminal<T: 'static>(
    launch: &AgentLaunch,
    window_key: &str,
    cx: &mut Context<T>,
) -> impl Future<Output = Result<(), String>> + use<T> {
    let started = Done::new();
    let store = TerminalStore::shared(cx);
    let tab_id = launch.terminal_id.clone();
    let done = started.clone();
    let watched = tab_id.clone();
    let watching = cx.observe(&store, move |_, store, cx| {
        // The open answers with the shell; the terminal runs from its first output.
        let opening = store
            .read(cx)
            .session(&watched)
            .is_some_and(|s| s.status == Status::Starting && s.shell.is_empty());
        if !opening {
            done.finish();
        }
    });
    open_agent_terminal(launch, window_key, cx);
    let app = cx.to_async();
    async move {
        started.await;
        drop(watching);
        app.update(|cx| {
            let failure = store.read(cx).session(&tab_id).and_then(|session| {
                (session.status == Status::Failed)
                    .then(|| session.error.clone().unwrap_or_default())
            });
            match failure {
                None => Ok(()),
                Some(error) if error.is_empty() => {
                    Err(t(cx, space::ADE_AGENT_DIALOG_LAUNCH_FAILED_ERROR, &[]))
                }
                Some(error) => Err(error),
            }
        })
    }
}

/// Sends `message` to the chosen session, or starts one for it.
async fn deliver(
    this: &WeakEntity<PlanView>,
    cx: &mut Flow,
    branch_id: &str,
    choice: &str,
    message: String,
) -> Result<Turn, Failure> {
    if choice != NEW_SESSION {
        let (turn, call) = this
            .update(cx, |this, cx| {
                let terminal_id = this
                    .sessions(cx)
                    .into_iter()
                    .find(|s| s.id == choice)
                    .map_or_else(String::new, |s| s.terminal_id);
                let turn = this.arm(terminal_id, true);
                let args = SendArgs {
                    session_id: choice.to_string(),
                    message,
                };
                let call = client::call(bridge::ADE_TASK_SERVICE_SEND, (args,), cx);
                (turn, call)
            })
            .map_err(gone)?;
        if let Err(error) = call.await {
            this.update(cx, |this, _| this.disarm(&turn))
                .map_err(gone)?;
            return Err(Failure::Message(error_text(&error)));
        }
        return Ok(turn);
    }
    let args = StartBranchArgs {
        branch_id: branch_id.to_string(),
        message,
    };
    let launch = cx
        .update(|_, cx| client::call(bridge::ADE_TASK_SERVICE_START_BRANCH, (args,), cx))
        .map_err(gone)?
        .await
        .map_err(|error| {
            if is_preparing(&error) {
                Failure::Preparing(error_text(&error))
            } else {
                Failure::Message(error_text(&error))
            }
        })?;
    let (turn, opened) = this
        .update(cx, |this, cx| {
            let turn = this.arm(launch.terminal_id.clone(), false);
            let opened = launch_agent_terminal(&launch, &this.window_key, cx);
            (turn, opened)
        })
        .map_err(gone)?;
    let Err(error) = opened.await else {
        return Ok(turn);
    };
    this.update(cx, |this, _| {
        this.disarm(&turn);
        Err(Failure::Message(error))
    })
    .map_err(gone)?
}
