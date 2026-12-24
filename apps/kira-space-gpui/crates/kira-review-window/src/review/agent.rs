//! The right pane: the task's orchestrator. Its terminal arrives with the window and goes back to
//! the window it came from before this one closes; with none running, a Start button.

use std::future::Future;
use std::pin::Pin;

use gpui::{
    App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, SharedString,
    Styled as _, Subscription, WeakEntity, Window, div, px,
};
use kira_core::log;
use kira_core::terminals::{Launch, Status, TerminalSession, TerminalStore};
use kira_core::text::t;
use kira_core::view::agent_start::{
    self, ServiceNames, ServicesGate, ensure_services, when_prepared,
};
use kira_core::windows::{FlushBarriers, FlushHandle};
use kira_i18n::messages::catalog::{common, space};
use kira_query::client::{self, Keep};
use kira_query::hub;
use kira_query::key::Key;
use kira_query::query::Query;
use kira_terminal::TerminalView;
use kira_ui::controls::{ButtonVariant, action_button};
use kira_ui::mark::{mark, text};
use kira_ui::overlay::tooltip_card;
use kira_ui::style::{KiraStyle as _, TextSize};
use kira_ui::tokens::{colours, lengths};
use kira_wire::adewire::{
    Board, Launch as AgentLaunch, ReposResult, ReviewWindowTarget, Session, SessionsResult,
    StartTaskArgs, WindowKeyArgs,
};
use kira_wire::bridge::{
    ADE_TASK_SERVICE_RETURN_REVIEW_AGENT, ADE_TASK_SERVICE_REVIEW_AGENT_TAKE,
    ADE_TASK_SERVICE_SESSIONS, ADE_TASK_SERVICE_START_TASK, ReturnReviewAgentArgs,
    ReviewAgentArrival,
};
use kira_wire::channels::ADETASK_REVIEW_AGENT;

use super::header;
use crate::queries;

const SCOPE: &str = "review";
/// The bridge's snapshot budget for one terminal.
const MAX_SNAPSHOT_BYTES: usize = 4 << 20;

/// The task's running orchestrator: its newest TUI session tied to no branch.
fn running_orchestrator<'a>(sessions: &'a [Session], task_id: &str) -> Option<&'a Session> {
    sessions
        .iter()
        .filter(|s| {
            s.task_id == task_id
                && s.mode == "tui"
                && s.branch_id.is_empty()
                && s.state == "running"
        })
        .max_by_key(|s| s.started_at)
}

/// The entry of a terminal that runs an agent in `cwd`.
fn agent_entry(terminal_id: &str, cwd: &str) -> TerminalSession {
    TerminalSession {
        tab_id: terminal_id.to_owned(),
        code_repo_id: String::new(),
        cwd: cwd.to_owned(),
        command: String::new(),
        status: Status::Running,
        exit_code: None,
        error: None,
        shell: String::new(),
    }
}

pub(crate) struct AgentPane {
    window_key: String,
    task_id: String,
    board: Option<Query<Board>>,
    sessions: Option<Query<SessionsResult>>,
    view: Option<(String, Entity<TerminalView>)>,
    /// Arrivals are taken one at a time; a push during a take asks for one more.
    taking: bool,
    take_again: bool,
    /// Set once the first take answered: a claim before it would race the arrival.
    arrived: bool,
    claimed: String,
    starting: bool,
    repos: Option<Query<ReposResult>>,
    gate: Entity<ServicesGate>,
    error: SharedString,
    _flush: FlushHandle,
    _subscriptions: Vec<Subscription>,
}

impl AgentPane {
    pub(crate) fn new(
        window_key: String,
        target: &ReviewWindowTarget,
        board: Option<Query<Board>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let sessions = Key::new(ADE_TASK_SERVICE_SESSIONS, &[])
            .ok()
            .map(|key| Query::new(&key, Keep::Idle, cx));
        let mut subscriptions: Vec<Subscription> = board.iter().map(|q| q.observe(cx)).collect();
        subscriptions.extend(sessions.iter().map(|q| q.observe(cx)));
        let repos = queries::repos(cx).ok();
        subscriptions.extend(repos.iter().map(|q| q.observe(cx)));
        let gate = cx.new(|cx| ServicesGate::new(window, cx));
        subscriptions.push(cx.observe(&gate, |_, _, cx| cx.notify()));
        let terminals = TerminalStore::shared(cx);
        subscriptions.push(cx.observe(&terminals, |_, _, cx| cx.notify()));
        let me = cx.weak_entity();
        subscriptions.push(hub::subscribe(ADETASK_REVIEW_AGENT, cx, move |_, cx| {
            me.update(cx, Self::take).ok();
        }));
        let me = cx.weak_entity();
        let flush = FlushBarriers::add(&window_key, move |cx| hand_back(&me, cx), cx);
        let mut pane = Self {
            window_key,
            task_id: target.task_id.clone(),
            board,
            sessions,
            view: None,
            taking: false,
            take_again: false,
            arrived: false,
            claimed: String::new(),
            starting: false,
            repos,
            gate,
            error: SharedString::default(),
            _flush: flush,
            _subscriptions: subscriptions,
        };
        pane.take(cx);
        pane
    }

    fn take(&mut self, cx: &mut Context<Self>) {
        if self.taking {
            self.take_again = true;
            return;
        }
        self.taking = true;
        let args = WindowKeyArgs {
            window_key: self.window_key.clone(),
        };
        let call = client::call(ADE_TASK_SERVICE_REVIEW_AGENT_TAKE, (args,), cx);
        cx.spawn(async move |this, cx| {
            let taken = call.wait().await;
            this.update(cx, |this, cx| {
                this.taking = false;
                this.arrived = true;
                match taken {
                    Ok(Some(arrival)) => this.adopt(&arrival, cx),
                    Ok(None) => {}
                    Err(error) => log::warn(SCOPE, "agent arrival failed", Some(&error)),
                }
                if std::mem::take(&mut this.take_again) {
                    this.take(cx);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn adopt(&mut self, arrival: &ReviewAgentArrival, cx: &mut Context<Self>) {
        let entry = agent_entry(&arrival.terminal_id, &arrival.cwd);
        let window_key = self.window_key.clone();
        self.claimed.clone_from(&arrival.terminal_id);
        TerminalStore::shared(cx).update(cx, |store, cx| {
            store.adopt_moved(entry, arrival.terminal.as_ref(), &window_key, cx);
        });
    }

    /// The orchestrator's terminal id and directory, once the sessions are read.
    fn orchestrator(&self, cx: &App) -> Option<(String, String)> {
        let sessions = self.sessions.as_ref()?.state(cx).data?;
        running_orchestrator(&sessions.sessions, &self.task_id)
            .filter(|s| !s.terminal_id.is_empty())
            .map(|s| (s.terminal_id.clone(), s.cwd.clone()))
    }

    /// Keeps the view on the orchestrator's terminal. A running one no window holds, as after a
    /// restart, is claimed; another window's terminal refuses the claim.
    fn follow(&mut self, cx: &mut Context<Self>) {
        let Some((terminal, cwd)) = self.orchestrator(cx) else {
            self.view = None;
            return;
        };
        let store = TerminalStore::shared(cx);
        if store.read(cx).session(&terminal).is_none() {
            self.view = None;
            if self.arrived && self.claimed != terminal {
                self.claimed.clone_from(&terminal);
                let entry = agent_entry(&terminal, &cwd);
                let window_key = self.window_key.clone();
                cx.defer(move |cx| {
                    store.update(cx, |store, cx| {
                        store.adopt(entry, (80, 24), "", &window_key, true, cx);
                    });
                });
            }
            return;
        }
        if self.view.as_ref().is_none_or(|(id, _)| *id != terminal) {
            let view = TerminalView::new(terminal.clone(), cx);
            self.view = Some((terminal, view));
        }
    }

    fn start(&mut self, cx: &mut Context<Self>) {
        self.starting = true;
        self.error = SharedString::default();
        let task_id = self.task_id.clone();
        let gate = self.gate.downgrade();
        cx.spawn(async move |this, cx| {
            let answer = if ensure_services(&gate, &task_id, cx).await {
                Some(
                    when_prepared(cx, |cx| {
                        let args = StartTaskArgs {
                            task_id: task_id.clone(),
                            provider: String::new(),
                        };
                        client::call(ADE_TASK_SERVICE_START_TASK, (args,), cx).wait()
                    })
                    .await,
                )
            } else {
                None
            };
            this.update(cx, |this, cx| {
                this.starting = false;
                match answer {
                    Some(Ok(launch)) => this.open(&launch, cx),
                    Some(Err(error)) => this.error = error.to_string().into(),
                    None => {}
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn open(&mut self, launch: &AgentLaunch, cx: &mut Context<Self>) {
        self.claimed.clone_from(&launch.terminal_id);
        let terminal = Launch {
            tab_id: launch.terminal_id.clone(),
            cwd: launch.cwd.clone(),
            cols: 80,
            rows: 24,
            window_key: self.window_key.clone(),
            command: launch.command.clone(),
            launch_kind: "agent".to_owned(),
            ..Launch::default()
        };
        TerminalStore::shared(cx).update(cx, |store, cx| store.open(terminal, cx));
    }

    fn off(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let board = self.board.as_ref().and_then(|q| q.state(cx).data);
        let startable = board.is_some_and(|board| {
            board
                .tasks
                .iter()
                .any(|task| task.id == self.task_id && task.orchestrator.state == "off")
        });
        let press = cx.listener(|this, (): &(), _, cx| this.start(cx));
        let start = startable.then(|| {
            action_button("ade-orchestrator-start")
                .variant(ButtonVariant::Toolbar)
                .icon("play")
                .label(t(cx, common::ACTION_START_LABEL, &[]))
                .tooltip(tooltip_card(t(
                    cx,
                    space::ADE_ORCHESTRATOR_START_TOOLTIP,
                    &[],
                )))
                .pending(self.starting)
                .on_press(move |window, cx| press(&(), window, cx))
        });
        div()
            .flex()
            .flex_col()
            .flex_1()
            .items_center()
            .justify_center()
            .gap(px(lengths::S_3))
            .p(px(lengths::S_4))
            .child(mark(
                "ade-review-agent-off",
                div()
                    .text_scale(TextSize::Md)
                    .text_color(colours::FG_MUTED.hsla())
                    .child(text(t(cx, space::ADE_REVIEW_AGENT_OFF_LABEL, &[]))),
            ))
            .children(start)
            .children((!self.error.is_empty()).then(|| {
                div()
                    .text_scale(TextSize::Sm)
                    .text_color(colours::ERROR.hsla())
                    .child(text(self.error.clone()))
            }))
    }
}

/// Before the close completes, hands the shown terminal back with its screen.
fn hand_back(pane: &WeakEntity<AgentPane>, cx: &mut App) -> Pin<Box<dyn Future<Output = ()>>> {
    let held = pane
        .update(cx, |pane, _| {
            let terminal = pane.view.take().map(|(id, _)| id)?;
            // Returned, so not to be claimed again.
            pane.claimed.clone_from(&terminal);
            Some((terminal, pane.window_key.clone()))
        })
        .ok()
        .flatten();
    let Some((terminal, window_key)) = held else {
        return Box::pin(async {});
    };
    let store = TerminalStore::shared(cx);
    let prepared = store.update(cx, |store, cx| store.prepare_move(&terminal, cx));
    let cx = cx.to_async();
    Box::pin(async move {
        let live = match prepared.await {
            Ok(true) => true,
            Ok(false) => return,
            Err(error) => {
                log::warn(SCOPE, "agent return failed", Some(&error));
                return;
            }
        };
        let call = cx.update(|cx| {
            let payload = store
                .read(cx)
                .move_payload(&terminal, live, MAX_SNAPSHOT_BYTES);
            let args = ReturnReviewAgentArgs {
                window_key,
                terminal_id: terminal.clone(),
                terminal: payload,
            };
            client::call(ADE_TASK_SERVICE_RETURN_REVIEW_AGENT, (args,), cx)
        });
        match call.wait().await {
            Ok(()) => cx.update(|cx| store.update(cx, |store, cx| store.detach(&terminal, cx))),
            Err(error) => {
                cx.update(|cx| store.read(cx).release_move(&terminal, cx));
                log::warn(SCOPE, "agent return failed", Some(&error));
            }
        }
    })
}

impl ServiceNames for AgentPane {
    fn task_title(&self, task_id: &str, cx: &Context<Self>) -> String {
        let board = self.board.as_ref().and_then(|q| q.state(cx).data);
        board
            .and_then(|board| queries::task_face(board, task_id, &header::untitled(cx)))
            .map(|(title, _)| title)
            .unwrap_or_default()
    }

    fn branch_name(&self, branch_id: &str, cx: &Context<Self>) -> Option<String> {
        let board = self.board.as_ref()?.state(cx).data?;
        let found = board.branches.iter().find(|b| b.id == branch_id)?;
        Some(found.name.clone())
    }

    fn repo_name(&self, code_repo_id: &str, cx: &Context<Self>) -> String {
        self.repos
            .as_ref()
            .and_then(|q| q.state(cx).data)
            .and_then(|repos| queries::repo_label(repos, code_repo_id))
            .unwrap_or_else(|| code_repo_id.to_owned())
    }
}

impl Render for AgentPane {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.follow(cx);
        let body = match &self.view {
            Some((_, view)) => div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .child(view.clone())
                .into_any_element(),
            None => self.off(cx).into_any_element(),
        };
        mark(
            "ade-review-agent",
            div()
                .flex()
                .flex_col()
                .size_full()
                .min_h_0()
                .child(body)
                .children(agent_start::services_dialog(&self.gate, self, cx)),
        )
    }
}
