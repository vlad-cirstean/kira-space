//! The one dialog a restart opens for scripts, containers and agents: the offer, its claim by one
//! window, the restore and the terminals it starts.

mod dialog;
mod rows;

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use gpui::{AppContext as _, Context, Entity, Subscription, Task, Window};
use kira_backend::CallError;
use kira_core::slices::SliceWindow;
use kira_core::tabs::repo::{OpenTerminal, TerminalLaunch};
use kira_core::tabs::store::TabsStore;
use kira_core::terminals::registry::Status;
use kira_core::terminals::store::{Launch, TerminalStore};
use kira_query::client;
use kira_ui::timer::Interval;
use kira_wire::bridge::{
    SESSION_RESTORE_SERVICE_CLAIM, SESSION_RESTORE_SERVICE_CLOSE, SESSION_RESTORE_SERVICE_RESTORE,
    SESSION_RESTORE_SERVICE_STATE,
};
use kira_wire::sessionrestore::{self, State};

/// How often an open offer with nothing ready is read again: an engine may still start.
const POLL: Duration = Duration::from_millis(5000);
const WORKSPACE: &str = "automations";
const COLS: i64 = 80;
const ROWS: i64 = 24;

pub(crate) struct RestoreHost {
    window_key: String,
    tabs: Entity<TabsStore>,
    state: Option<State>,
    /// `None` until asked; then whether this window shows the offer.
    claim: Option<bool>,
    closed: bool,
    /// Ids the person unchecked, so late rows start checked.
    excluded: HashSet<String>,
    /// Second choices the person set.
    choices: HashMap<String, bool>,
    show_unavailable: bool,
    pending: bool,
    call_error: String,
    /// Failures of the last restore by row or container id.
    errors: HashMap<String, String>,
    /// Terminals the restore started that have not answered yet: row id and terminal id.
    starting: Vec<(String, String)>,
    /// The restore answered with no failure; closes once every terminal is up.
    answered: bool,
    _fetch: Option<Task<()>>,
    _poll: Option<Interval>,
    _subscriptions: Vec<Subscription>,
}

impl RestoreHost {
    pub(crate) fn new(win: &SliceWindow, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let terminals = TerminalStore::shared(cx);
        let subscriptions = vec![
            cx.observe(&terminals, |this, _, cx| this.settle(cx)),
            cx.observe_window_activation(window, |this, window, cx| {
                if window.is_window_active() {
                    this.fetch(cx);
                }
            }),
        ];
        let mut this = Self {
            window_key: win.key.clone(),
            tabs: win.stores.tabs.clone(),
            state: None,
            claim: None,
            closed: false,
            excluded: HashSet::new(),
            choices: HashMap::new(),
            show_unavailable: false,
            pending: false,
            call_error: String::new(),
            errors: HashMap::new(),
            starting: Vec::new(),
            answered: false,
            _fetch: None,
            _poll: None,
            _subscriptions: subscriptions,
        };
        this.fetch(cx);
        this
    }

    fn fetch(&mut self, cx: &mut Context<Self>) {
        if self.closed {
            return;
        }
        let call = client::call(SESSION_RESTORE_SERVICE_STATE, [(); 0], cx);
        self._fetch = Some(cx.spawn(async move |this, cx| {
            let answer = call.wait().await;
            this.update(cx, |this, cx| this.offered(answer, cx)).ok();
        }));
    }

    fn offered(&mut self, answer: Result<State, CallError>, cx: &mut Context<Self>) {
        // A failed read leaves no offer; the next activation reads again.
        let Ok(state) = answer else { return };
        let ready = rows::has_ready(&state);
        self._poll = (state.open && !ready)
            .then(|| Interval::new(POLL, cx, |this: &mut Self, cx| this.fetch(cx)));
        let claim = state.open && ready && self.claim.is_none();
        self.state = Some(state);
        cx.notify();
        if !claim {
            return;
        }
        self.claim = Some(false);
        let call = client::call(SESSION_RESTORE_SERVICE_CLAIM, [(); 0], cx);
        cx.spawn(async move |this, cx| {
            let won = call.wait().await.unwrap_or(false);
            this.update(cx, |this, cx| {
                this.claim = Some(won);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// The offer while this window shows it.
    fn shown(&self) -> Option<&State> {
        self.state
            .as_ref()
            .filter(|_| !self.closed && self.claim == Some(true))
    }

    fn hide(&mut self, cx: &mut Context<Self>) {
        self.closed = true;
        self._poll = None;
        cx.notify();
    }

    /// The X: restores nothing and ends the offer.
    fn dismiss(&mut self, cx: &mut Context<Self>) {
        let call = client::call(SESSION_RESTORE_SERVICE_CLOSE, [(); 0], cx);
        // The offer is per boot: nothing stays pending on a failed close.
        cx.background_spawn(async move {
            let _ = call.wait().await;
        })
        .detach();
        self.hide(cx);
    }

    fn submit(&mut self, args: sessionrestore::Args, cx: &mut Context<Self>) {
        if self.pending {
            return;
        }
        self.pending = true;
        self.answered = false;
        self.call_error.clear();
        self.errors.clear();
        cx.notify();
        let call = client::call(SESSION_RESTORE_SERVICE_RESTORE, (args,), cx);
        cx.spawn(async move |this, cx| {
            let answer = call.wait().await;
            this.update(cx, |this, cx| this.restored(answer, cx)).ok();
        })
        .detach();
    }

    fn restored(
        &mut self,
        answer: Result<sessionrestore::Result, CallError>,
        cx: &mut Context<Self>,
    ) {
        let result = match answer {
            Ok(result) => result,
            Err(error) => {
                self.pending = false;
                self.call_error = kira_query::error::error_text(&error);
                cx.notify();
                return;
            }
        };
        for outcome in &result.scripts {
            if outcome.started.is_none() {
                self.errors
                    .insert(outcome.run_id.clone(), outcome.error.clone());
            }
        }
        for item in result.docker.iter().flat_map(|d| &d.items) {
            if !item.ok {
                self.errors.insert(item.id.clone(), item.error.clone());
            }
        }
        // Script tabs open before agent ones, so a script's run row exists.
        self.open_scripts(&result, cx);
        for agent in &result.agents {
            if !agent.error.is_empty() {
                self.errors.insert(agent.id.clone(), agent.error.clone());
            }
            if let Some(launch) = &agent.launch {
                self.start(
                    &agent.id,
                    Launch {
                        tab_id: launch.terminal_id.clone(),
                        cwd: launch.cwd.clone(),
                        command: launch.command.clone(),
                        launch_kind: "agent".into(),
                        ..Launch::default()
                    },
                    cx,
                );
            }
        }
        self.answered = true;
        self.settle(cx);
        cx.notify();
    }

    fn open_scripts(&mut self, result: &sessionrestore::Result, cx: &mut Context<Self>) {
        let Some(state) = &self.state else { return };
        let mut terminals = Vec::new();
        for outcome in &result.scripts {
            let item = state.scripts.iter().find(|i| i.run_id == outcome.run_id);
            let (Some(item), Some(started)) = (item, &outcome.started) else {
                continue;
            };
            let Some(terminal) = &started.terminal else {
                self.tabs.update(cx, |tabs, cx| {
                    tabs.open(dialog::run_tab(item, &started.run_id), cx);
                });
                continue;
            };
            let open = OpenTerminal {
                workspace_id: WORKSPACE.into(),
                cwd: terminal.cwd.clone(),
                launch: Some(TerminalLaunch {
                    command: item.command.clone(),
                    label: item.script_name.clone(),
                    color: Some(item.color.clone()),
                    kind: Some("script".into()),
                    script_id: item.script_id.clone(),
                    launch_token: terminal.token.clone(),
                    task_id: item.task_id.clone(),
                    branch_id: item.branch_id.clone(),
                    ..TerminalLaunch::default()
                }),
                ..OpenTerminal::default()
            };
            let opened = self
                .tabs
                .update(cx, |tabs, cx| tabs.open_terminal(open, cx));
            // Started here, not at the view's first layout: the tab may sit in a hidden module.
            terminals.push((
                item.run_id.clone(),
                Launch {
                    tab_id: opened.id,
                    cwd: terminal.cwd.clone(),
                    command: item.command.clone(),
                    launch_kind: "script".into(),
                    script_id: item.script_id.clone(),
                    launch_token: terminal.token.clone(),
                    ..Launch::default()
                },
            ));
        }
        for (row, launch) in terminals {
            self.start(&row, launch, cx);
        }
    }

    fn start(&mut self, row: &str, launch: Launch, cx: &mut Context<Self>) {
        self.starting.push((row.to_owned(), launch.tab_id.clone()));
        let launch = Launch {
            cols: COLS,
            rows: ROWS,
            window_key: self.window_key.clone(),
            ..launch
        };
        TerminalStore::shared(cx).update(cx, |store, cx| store.open(launch, cx));
    }

    /// Takes the answers of the started terminals; closes the dialog when everything is up.
    fn settle(&mut self, cx: &mut Context<Self>) {
        if !self.pending || !self.answered {
            return;
        }
        let store = TerminalStore::shared(cx);
        let mut failed = Vec::new();
        self.starting.retain(|(row, tab)| {
            let Some(session) = store.read(cx).session(tab) else {
                return false;
            };
            if session.status == Status::Failed {
                failed.push((row.clone(), session.error.clone().unwrap_or_default()));
                return false;
            }
            // Answered once the shell is known; output may come much later.
            session.status == Status::Starting && session.shell.is_empty()
        });
        self.errors.extend(failed);
        if !self.starting.is_empty() {
            return;
        }
        self.pending = false;
        if self.errors.is_empty() {
            self.hide(cx);
        } else {
            self.fetch(cx);
            cx.notify();
        }
    }
}
