//! The app's terminal sessions against the backend: the event stream, open and claim, writes in
//! order, resizes, and the two sides of a tab move.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use gpui::{App, AsyncApp, Context, Entity, FutureExt as _, Subscription, Task};
use kira_backend::CallError;
use kira_i18n::messages::catalog::workbench;
use kira_query::{
    client,
    error::{error_text, has_code},
    hub,
};
use kira_wire::Channel;
use kira_wire::bridge::{
    TERMINAL_SERVICE_ADOPT, TERMINAL_SERVICE_CLAIM, TERMINAL_SERVICE_CLOSE,
    TERMINAL_SERVICE_DEFAULT_CWD, TERMINAL_SERVICE_HOLD, TERMINAL_SERVICE_OPEN,
    TERMINAL_SERVICE_RELEASE, TERMINAL_SERVICE_RESIZE, TERMINAL_SERVICE_WRITE, TabTerminal,
};
use kira_wire::channels::TERMINAL_DATA;
use kira_wire::terminal::{AdoptArgs, CloseArgs, Event, HoldArgs, OpenArgs, ResizeArgs, WriteArgs};

use crate::behaviour::ordered::OrderedWrites;
use crate::log;
use crate::stores::Shared;
use crate::terminals::{
    AdoptedOutput, Output, Status, TerminalSession, Terminals, Transport, transport::Opened,
};
use crate::text::t;

/// How long a move waits for the events sent before it.
const MOVE_SETTLE: Duration = Duration::from_millis(2000);
const SCOPE: &str = "terminals";
/// The screen a terminal handed to another window carries at most.
const HAND_OVER_BYTES: usize = 4 << 20;

/// Hands a live terminal to the window `send` moves it to, screen included: detached when `taken`
/// says the move happened, else its output resumes here. `None` when nothing live could be held.
pub async fn hand_over<T, E, F>(
    store: &Entity<TerminalStore>,
    terminal: &str,
    cx: &mut AsyncApp,
    send: impl FnOnce(Option<TabTerminal>, &mut App) -> F,
    taken: impl FnOnce(&T) -> bool,
) -> Option<Result<T, E>>
where
    F: Future<Output = Result<T, E>>,
{
    let prepared = store.update(cx, |store, cx| store.prepare_move(terminal, cx));
    match prepared.await {
        Ok(true) => {}
        Ok(false) => return None,
        Err(error) => {
            log::warn(SCOPE, "hand over failed", Some(&error));
            return None;
        }
    }
    let call = cx.update(|cx| {
        let payload = store.read(cx).move_payload(terminal, true, HAND_OVER_BYTES);
        send(payload, cx)
    });
    let sent = call.await;
    cx.update(|cx| {
        if sent.as_ref().is_ok_and(taken) {
            store.update(cx, |store, cx| store.detach_moved(terminal, cx));
        } else {
            store.read(cx).release_move(terminal, cx);
        }
    });
    Some(sent)
}

/// The grid a terminal starts at before any view has measured one, as columns and rows.
pub const START_SIZE: (i64, i64) = (80, 24);

/// What one terminal is started with.
#[derive(Clone, Debug, Default)]
pub struct Launch {
    pub tab_id: String,
    pub code_repo_id: String,
    pub cwd: String,
    pub cols: i64,
    pub rows: i64,
    pub window_key: String,
    /// Empty means a plain login shell.
    pub command: String,
    pub launch_kind: String,
    pub script_id: String,
    pub launch_token: String,
}

type Waiter = async_channel::Sender<()>;
/// Tabs served by a [`Transport`] in place of the terminal service; shared with the write lanes.
type Transports = Rc<RefCell<HashMap<String, Rc<dyn Transport>>>>;

fn status_name(status: Status) -> &'static str {
    match status {
        Status::Starting => "starting",
        Status::Running => "running",
        Status::Exited => "exited",
        Status::Failed => "failed",
    }
}

fn status_of(name: &str) -> Status {
    match name {
        "running" => Status::Running,
        "starting" => Status::Starting,
        "failed" => Status::Failed,
        _ => Status::Exited,
    }
}

pub struct TerminalStore {
    pub terminals: Terminals,
    writes: OrderedWrites<u8>,
    routed: HashMap<String, Vec<(i64, Waiter)>>,
    exited: HashMap<String, Vec<Waiter>>,
    transports: Transports,
    /// One subscription per event channel, by its name.
    feeds: HashMap<&'static str, Subscription>,
}

impl TerminalStore {
    /// The app's one store, subscribed to the terminal events from its first use, so no output
    /// races a launch.
    pub fn shared(cx: &mut App) -> Entity<Self> {
        Shared::get_or_new(cx, Self::new)
    }

    fn new(cx: &mut Context<Self>) -> Self {
        let mut feeds = HashMap::new();
        feeds.insert(TERMINAL_DATA.name(), Self::listen(TERMINAL_DATA, cx));
        let call = client::call(TERMINAL_SERVICE_DEFAULT_CWD, [], cx);
        cx.spawn(async move |this, cx| match call.wait().await {
            Ok(found) => {
                this.update(cx, |this, cx| {
                    this.terminals.default_cwd = found.path;
                    cx.notify();
                })
                .ok();
            }
            Err(error) => log::warn(SCOPE, "no default directory", Some(&error)),
        })
        .detach();
        let executor = cx.to_async();
        let transports = Transports::default();
        let routes = transports.clone();
        Self {
            terminals: Terminals::default(),
            writes: OrderedWrites::new(
                move |id, bytes| {
                    let routed = routes.borrow().get(id).cloned();
                    if let Some(transport) = routed {
                        let (executor, id) = (executor.clone(), id.to_owned());
                        return Box::pin(async move {
                            let sent = executor.update(|cx| transport.write(&id, bytes, cx));
                            sent.await
                        });
                    }
                    let args = WriteArgs {
                        terminal_id: id.to_owned(),
                        data: STANDARD.encode(bytes),
                    };
                    let executor = executor.clone();
                    Box::pin(async move {
                        let call =
                            executor.update(|cx| client::call(TERMINAL_SERVICE_WRITE, (args,), cx));
                        call.wait().await
                    })
                },
                |id, error| log::warn(SCOPE, &format!("{id}: write failed"), Some(&error)),
            ),
            routed: HashMap::new(),
            exited: HashMap::new(),
            transports,
            feeds,
        }
    }

    fn listen(channel: Channel<Event>, cx: &mut Context<Self>) -> Subscription {
        let weak = cx.entity().downgrade();
        hub::subscribe(channel, cx, move |push, cx| match push.payload {
            Ok(event) => {
                weak.update(cx, |this, cx| this.receive(event, cx)).ok();
            }
            Err(error) => log::warn(SCOPE, "unreadable terminal event", Some(&error)),
        })
    }

    /// Serves `tab_id` from `transport` from its next open on, until the tab is closed.
    pub fn use_transport(
        &mut self,
        tab_id: &str,
        transport: Rc<dyn Transport>,
        cx: &mut Context<Self>,
    ) {
        let feed = transport.feed();
        self.feeds
            .entry(feed.name())
            .or_insert_with(|| Self::listen(feed, cx));
        self.transports
            .borrow_mut()
            .insert(tab_id.to_owned(), transport);
    }

    fn transport(&self, tab_id: &str) -> Option<Rc<dyn Transport>> {
        self.transports.borrow().get(tab_id).cloned()
    }

    fn receive(&mut self, event: Event, cx: &mut Context<Self>) {
        let bytes = if event.data.is_empty() {
            Vec::new()
        } else {
            match STANDARD.decode(&event.data) {
                Ok(bytes) => bytes,
                Err(error) => {
                    log::warn(SCOPE, "unreadable terminal data", Some(&error));
                    Vec::new()
                }
            }
        };
        let id = event.terminal_id.clone();
        let before = self.terminals.session(&id).map(|s| s.status);
        self.terminals.receive(Output {
            terminal_id: id.clone(),
            bytes,
            end: Some(event.end),
            exited: event.exited,
            exit_code: event.exit_code,
            error: event.error,
        });
        self.wake(&id);
        // Output alone redraws nothing that reads the store; the screen redraws from its sink.
        if before != self.terminals.session(&id).map(|s| s.status) {
            cx.notify();
        }
    }

    /// Ends the waits the last change satisfied.
    fn wake(&mut self, id: &str) {
        if let Some(waiters) = self.routed.get_mut(id) {
            let terminals = &self.terminals;
            waiters.retain(|(end, done)| {
                let reached = terminals.routed_reached(id, *end);
                if reached {
                    done.try_send(()).ok();
                }
                !reached
            });
        }
        if !self.terminals.is_running(id) {
            for done in self.exited.remove(id).unwrap_or_default() {
                done.try_send(()).ok();
            }
        }
    }

    /// The store, when some terminal made it already.
    pub fn try_shared(cx: &App) -> Option<Entity<Self>> {
        Shared::<Self>::try_get(cx)
    }

    /// The tab's screen for a move, with its size in cells.
    pub fn snapshot(&self, tab_id: &str, max_bytes: usize) -> (String, i64, i64) {
        let (cols, rows) = self.terminals.last_size(tab_id).unwrap_or(START_SIZE);
        (self.terminals.screen_text(tab_id, max_bytes), cols, rows)
    }

    /// Drops from `starting` (key and tab) every terminal that answered, and gives the errors of
    /// those that failed. A terminal has answered once its shell is known; output may come later.
    pub fn take_failed<K: Clone>(&self, starting: &mut Vec<(K, String)>) -> Vec<(K, String)> {
        let mut failed = Vec::new();
        starting.retain(|(key, tab)| {
            let Some(session) = self.session(tab) else {
                return false;
            };
            if session.status == Status::Failed {
                failed.push((key.clone(), session.error.clone().unwrap_or_default()));
                return false;
            }
            session.status == Status::Starting && session.shell.is_empty()
        });
        failed
    }

    pub fn session(&self, tab_id: &str) -> Option<&TerminalSession> {
        self.terminals.session(tab_id)
    }

    /// Starts the terminal of a tab. A script run that outlived an app update still runs on the
    /// backend and waits for a window: it is claimed instead of opened twice.
    pub fn open(&mut self, launch: Launch, cx: &mut Context<Self>) {
        let tab_id = launch.tab_id.clone();
        self.terminals
            .register(&tab_id, &launch.code_repo_id, &launch.cwd, &launch.command);
        self.terminals.set_size(&tab_id, launch.cols, launch.rows);
        cx.notify();
        if let Some(transport) = self.transport(&tab_id) {
            let opened = transport.open(&launch, cx);
            self.opened(tab_id, opened, cx);
            return;
        }
        if launch.script_id.is_empty() {
            self.send_open(launch, cx);
            return;
        }
        self.terminals
            .begin_claim(&tab_id, &launch.code_repo_id, &launch.cwd, &launch.command);
        let call = client::call(TERMINAL_SERVICE_CLAIM, (adopt_args(&launch),), cx);
        cx.spawn(async move |this, cx| {
            let claimed = call.wait().await;
            this.update(cx, |this, cx| match claimed {
                Ok(held) => this.replay(&launch.tab_id, held.into(), cx),
                Err(error) => {
                    // Nothing waiting is the normal case.
                    if !is_contract(&error) {
                        log::warn(
                            SCOPE,
                            &format!("{}: claim failed", launch.tab_id),
                            Some(&error),
                        );
                    }
                    this.terminals.end_claim_failed(&launch.tab_id);
                    this.send_open(launch, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    fn send_open(&mut self, launch: Launch, cx: &mut Context<Self>) {
        let cwd = self
            .terminals
            .session(&launch.tab_id)
            .map(|s| s.cwd.clone())
            .unwrap_or_default();
        let args = OpenArgs {
            terminal_id: launch.tab_id.clone(),
            cwd,
            cols: launch.cols,
            rows: launch.rows,
            window_key: launch.window_key,
            command: launch.command,
            launch_kind: launch.launch_kind,
            script_id: launch.script_id,
            script_launch_token: launch.launch_token,
            ..OpenArgs::default()
        };
        let call = client::call(TERMINAL_SERVICE_OPEN, (args,), cx);
        let opened = async move { call.wait().await.map(|opened| opened.shell) };
        self.opened(launch.tab_id, Box::pin(opened), cx);
    }

    fn opened(&mut self, tab_id: String, opened: Opened, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let opened = opened.await;
            this.update(cx, |this, cx| {
                match opened {
                    Ok(shell) => this.terminals.set_shell(&tab_id, shell),
                    Err(error) => this.terminals.fail(&tab_id, error_text(&error)),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn write(&self, tab_id: &str, bytes: Vec<u8>, cx: &App) {
        self.writes.write(tab_id, bytes, cx);
    }

    pub fn resize(&mut self, tab_id: &str, cols: i64, rows: i64, cx: &mut App) {
        if self.terminals.last_size(tab_id) == Some((cols, rows)) {
            return;
        }
        self.terminals.set_size(tab_id, cols, rows);
        // An ended process has no size to follow.
        if matches!(
            self.terminals.session(tab_id).map(|s| s.status),
            Some(Status::Exited | Status::Failed)
        ) {
            return;
        }
        if let Some(transport) = self.transport(tab_id) {
            transport.resize(tab_id, cols, rows, cx);
            return;
        }
        let args = ResizeArgs {
            terminal_id: tab_id.to_owned(),
            cols,
            rows,
        };
        let call = client::call(TERMINAL_SERVICE_RESIZE, (args,), cx);
        log::fire(call, SCOPE, "resize failed", cx);
    }

    /// Kills the process and drops the session. Called for every closed tab, so an id without a
    /// session costs nothing.
    pub fn close(&mut self, tab_id: &str, cx: &mut Context<Self>) {
        if self.terminals.session(tab_id).is_none() {
            return;
        }
        let transport = self.transport(tab_id);
        self.detach(tab_id, cx);
        if let Some(transport) = transport {
            transport.close(tab_id, cx);
            return;
        }
        let args = CloseArgs {
            terminal_id: tab_id.to_owned(),
        };
        let call = client::call(TERMINAL_SERVICE_CLOSE, (args,), cx);
        log::fire(call, SCOPE, "close failed", cx);
    }

    /// The session moved to another window: drops every local trace, the process stays.
    pub fn detach(&mut self, tab_id: &str, cx: &mut Context<Self>) {
        self.terminals.forget(tab_id);
        self.writes.drop_lane(tab_id);
        self.transports.borrow_mut().remove(tab_id);
        self.routed.remove(tab_id);
        for done in self.exited.remove(tab_id).unwrap_or_default() {
            done.try_send(()).ok();
        }
        cx.notify();
    }

    /// [`Self::detach`] at the end of a move. The target window shares this store: when it took the
    /// session over before the move's answer came, the session stays.
    pub fn detach_moved(&mut self, tab_id: &str, cx: &mut Context<Self>) {
        if self.terminals.forget_left(tab_id) {
            self.detach(tab_id, cx);
        }
    }

    /// The backend restarted, so no process is left: see [`Terminals::end_all`]. Queued writes are
    /// dropped and waiting moves go on.
    pub fn end_all(&mut self, message: &str, cx: &mut Context<Self>) {
        for id in self.terminals.end_all(message) {
            self.writes.drop_lane(&id);
        }
        // Their senders drop, which ends the waits.
        self.routed.clear();
        for done in self.exited.drain().flat_map(|(_, waiters)| waiters) {
            done.try_send(()).ok();
        }
        cx.notify();
    }

    /// Source side of a move: holds a live session's output and waits for every event already
    /// sent. `true` when the process is live, so the target takes its output over.
    pub fn prepare_move(
        &mut self,
        tab_id: &str,
        cx: &mut Context<Self>,
    ) -> Task<Result<bool, String>> {
        let Some(status) = self.terminals.session(tab_id).map(|s| s.status) else {
            return Task::ready(Err("terminal has no session".to_owned()));
        };
        self.terminals.leave(tab_id);
        if status != Status::Running {
            return Task::ready(Ok(false));
        }
        let args = HoldArgs {
            terminal_id: tab_id.to_owned(),
        };
        let call = client::call(TERMINAL_SERVICE_HOLD, (args,), cx);
        let id = tab_id.to_owned();
        cx.spawn(async move |this, cx| {
            let held = call.wait().await.map_err(|e| error_text(&e))?;
            let (done, wait) = async_channel::bounded(1);
            this.update(cx, |this, _| {
                if held.live {
                    this.routed
                        .entry(id.clone())
                        .or_default()
                        .push((held.end, done));
                } else {
                    // The shell ended after this window last saw it run: the target adopts the
                    // recorded exit.
                    this.exited.entry(id.clone()).or_default().push(done);
                }
                this.wake(&id);
            })
            .map_err(|e| e.to_string())?;
            let executor = cx.background_executor().clone();
            // A late event only shortens the snapshot: the backend replays what it holds.
            wait.recv().with_timeout(MOVE_SETTLE, &executor).await.ok();
            Ok(held.live)
        })
    }

    /// Ends the hold of a move that failed: the backend replays the held bytes here.
    pub fn release_move(&self, tab_id: &str, cx: &App) {
        let args = HoldArgs {
            terminal_id: tab_id.to_owned(),
        };
        let call = client::call(TERMINAL_SERVICE_RELEASE, (args,), cx);
        log::fire(call, SCOPE, "release failed", cx);
    }

    /// The screen and state a move hands over; `live` is what [`Self::prepare_move`] answered.
    pub fn move_payload(&self, tab_id: &str, live: bool, max_bytes: usize) -> Option<TabTerminal> {
        let session = self.session(tab_id)?;
        let status = self.terminals.move_status(tab_id, live)?;
        let (snapshot, cols, rows) = self.snapshot(tab_id, max_bytes);
        Some(TabTerminal {
            snapshot,
            cols,
            rows,
            status: status_name(status).to_owned(),
            exit_code: session.exit_code,
            error: session.error.clone().unwrap_or_default(),
            shell: session.shell.clone(),
        })
    }

    /// Adopts a moved terminal with its screen. `entry` names it; status, exit and shell come from
    /// `moved`, and without a screen it counts as running.
    pub fn adopt_moved(
        &mut self,
        mut entry: TerminalSession,
        moved: Option<&TabTerminal>,
        window_key: &str,
        cx: &mut Context<Self>,
    ) {
        let Some(moved) = moved else {
            entry.status = Status::Running;
            self.adopt(entry, (0, 0), "", window_key, false, cx);
            return;
        };
        entry.status = status_of(&moved.status);
        entry.exit_code = moved.exit_code;
        entry.error = (!moved.error.is_empty()).then(|| moved.error.clone());
        entry.shell.clone_from(&moved.shell);
        self.adopt(
            entry,
            (moved.cols, moved.rows),
            &moved.snapshot,
            window_key,
            false,
            cx,
        );
    }

    /// Takes a running terminal that no window holds.
    pub fn claim(
        &mut self,
        terminal_id: &str,
        cwd: &str,
        size: (i64, i64),
        window_key: &str,
        cx: &mut Context<Self>,
    ) {
        let entry = TerminalSession::running(terminal_id, cwd);
        self.adopt(entry, size, "", window_key, true, cx);
    }

    /// Target side of a move, or the claim of a terminal no window owns (`claim`): re-creates the
    /// session and, when it runs, takes over its output.
    pub fn adopt(
        &mut self,
        entry: TerminalSession,
        size: (i64, i64),
        snapshot: &str,
        window_key: &str,
        claim: bool,
        cx: &mut Context<Self>,
    ) {
        let tab_id = entry.tab_id.clone();
        let Some(adoption) = self.terminals.begin_adopt(entry, size, snapshot, claim) else {
            return;
        };
        cx.notify();
        if !adoption.running {
            return;
        }
        let args = AdoptArgs {
            terminal_id: tab_id.clone(),
            window_key: window_key.to_owned(),
        };
        let method = if claim {
            TERMINAL_SERVICE_CLAIM
        } else {
            TERMINAL_SERVICE_ADOPT
        };
        let call = client::call(method, (args,), cx);
        cx.spawn(async move |this, cx| {
            let taken = call.wait().await;
            this.update(cx, |this, cx| {
                match taken {
                    Ok(held) => this.replay(&tab_id, held.into(), cx),
                    Err(error) => {
                        log::warn(SCOPE, &format!("{tab_id}: adopt failed"), Some(&error));
                        this.terminals
                            .fail_adopt(&tab_id, adoption, error_text(&error));
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn replay(&mut self, tab_id: &str, held: AdoptedOutput, cx: &mut Context<Self>) {
        let notice = t(cx, workbench::TERMINAL_MOVE_TRUNCATED_STATUS, &[]);
        self.terminals.replay_adopted(tab_id, held, &notice);
        self.wake(tab_id);
        cx.notify();
    }
}

fn adopt_args(launch: &Launch) -> AdoptArgs {
    AdoptArgs {
        terminal_id: launch.tab_id.clone(),
        window_key: launch.window_key.clone(),
    }
}

fn is_contract(error: &CallError) -> bool {
    has_code(error, "E_CONTRACT")
}

impl From<kira_wire::terminal::AdoptResult> for AdoptedOutput {
    fn from(result: kira_wire::terminal::AdoptResult) -> Self {
        let data = STANDARD.decode(&result.data).unwrap_or_else(|error| {
            log::warn(SCOPE, "unreadable held output", Some(&error));
            Vec::new()
        });
        Self {
            data,
            end: result.end,
            truncated: result.truncated,
            exited: result.exited,
            exit_code: result.exit_code,
            error: result.error,
        }
    }
}
