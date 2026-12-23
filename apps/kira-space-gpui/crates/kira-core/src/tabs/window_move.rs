//! Moves tabs to another window, and takes in what another window hands over. A live terminal
//! goes with its screen: the source holds its output until the target adopts it.

use gpui::{App, Context, Entity, Subscription, WeakEntity};
use kira_query::{client, hub};
use kira_wire::bridge::{
    TABS_SERVICE_CAPABILITIES, TABS_SERVICE_CLOSE_EMPTY_WINDOW, TABS_SERVICE_INBOUND,
    TABS_SERVICE_MOVE, TABS_SERVICE_TARGETS, TabDrop, TabInbound, TabTerminal, TabWindowTarget,
    TabsListArgs, TabsMoveArgs,
};
use kira_wire::channels::{TABS_INBOUND, WINDOWS_CHANGED};
use kira_wire::model::TabRecord;

use super::state::TerminalState;
use super::store::TabsStore;
use crate::log;
use crate::mode::ModeStore;
use crate::terminals::{Status, TerminalSession, TerminalStore};
use crate::windows::WindowIdentity;

const SCOPE: &str = "tabs";
const AUTOMATIONS: &str = "automations";
const SCRIPT_RUN: &str = "script-run";
const TERMINAL: &str = "terminal";
/// The bridge's snapshot budget: 4 MiB a tab, 16 MiB a move.
const TAB_SNAPSHOT_BYTES: usize = 4 << 20;
const MOVE_SNAPSHOT_BYTES: usize = 16 << 20;

/// Where a move sends its tabs.
#[derive(Clone, Debug)]
pub enum MoveTo {
    NewWindow,
    Window(String),
    /// Released outside this window: the backend picks the window under the pointer.
    Drop(TabDrop),
}

pub struct TabWindowMove {
    window: WindowIdentity,
    tabs: WeakEntity<TabsStore>,
    mode: Entity<ModeStore>,
    drag_out: bool,
    targets: Vec<TabWindowTarget>,
    /// One move at a time: a double drop never holds a terminal twice.
    moving: bool,
    pulling: bool,
    pull_again: bool,
    _subscriptions: [Subscription; 2],
}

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

impl TabWindowMove {
    pub fn new(
        window: WindowIdentity,
        tabs: &Entity<TabsStore>,
        mode: Entity<ModeStore>,
        cx: &mut Context<Self>,
    ) -> Self {
        let nudged = cx.weak_entity();
        let changed = cx.weak_entity();
        let subscriptions = [
            hub::subscribe(TABS_INBOUND, cx, move |_, cx| {
                nudged.update(cx, |this, cx| this.pull(cx)).ok();
            }),
            hub::subscribe(WINDOWS_CHANGED, cx, move |_, cx| {
                changed.update(cx, |this, cx| this.read_targets(cx)).ok();
            }),
        ];
        let caps = client::call(TABS_SERVICE_CAPABILITIES, [], cx);
        cx.spawn(async move |this, cx| {
            let Ok(caps) = caps.wait().await else { return };
            this.update(cx, |this, cx| {
                this.drag_out = caps.drag_out;
                cx.notify();
            })
            .ok();
        })
        .detach();
        let mut this = Self {
            window,
            tabs: tabs.downgrade(),
            mode,
            drag_out: false,
            targets: Vec::new(),
            moving: false,
            pulling: false,
            pull_again: false,
            _subscriptions: subscriptions,
        };
        this.read_targets(cx);
        this
    }

    /// Whether this desktop takes a tab dropped outside the window.
    pub fn drag_out(&self) -> bool {
        self.drag_out
    }

    pub fn targets(&self) -> &[TabWindowTarget] {
        &self.targets
    }

    fn list_args(&self) -> (TabsListArgs,) {
        (TabsListArgs {
            window_key: self.window.key.clone(),
        },)
    }

    fn read_targets(&mut self, cx: &mut Context<Self>) {
        let call = client::call(TABS_SERVICE_TARGETS, self.list_args(), cx);
        cx.spawn(async move |this, cx| {
            let Ok(targets) = call.wait().await else {
                return;
            };
            this.update(cx, |this, cx| {
                this.targets = targets;
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Module tabs, script runs and started terminals of Automations move; a repository's tabs
    /// and the files window's stay.
    pub fn can_move(&self, store: &TabsStore, tab: &TabRecord, cx: &App) -> bool {
        if self.window.is_files_window() {
            return false;
        }
        if tab.kind == SCRIPT_RUN || store.kind(&tab.kind).is_some_and(|k| k.module().is_some()) {
            return true;
        }
        tab.kind == TERMINAL
            && tab.workspace_id.as_deref() == Some(AUTOMATIONS)
            && TerminalStore::try_shared(cx).is_none_or(|t| {
                t.read(cx)
                    .session(&tab.id)
                    .is_none_or(|s| s.status != Status::Starting)
            })
    }

    pub fn move_tabs(&mut self, ids: Vec<String>, to: MoveTo, cx: &mut Context<Self>) {
        let Some(tabs) = self.tabs.upgrade() else {
            return;
        };
        let store = tabs.read(cx);
        let ids: Vec<String> = ids
            .into_iter()
            .filter(|id| store.tab(id).is_some_and(|t| self.can_move(store, t, cx)))
            .collect();
        if self.moving || ids.is_empty() {
            return;
        }
        self.moving = true;
        let window_key = self.window.key.clone();
        cx.spawn(async move |this, cx| {
            if let Err(error) = run_move(&tabs, window_key, ids, to, cx).await {
                log::error(SCOPE, "move failed", Some(&error));
            }
            this.update(cx, |this, _| this.moving = false).ok();
        })
        .detach();
    }

    /// Takes in every tab waiting for this window; one pull at a time.
    pub fn pull(&mut self, cx: &mut Context<Self>) {
        if self.pulling {
            self.pull_again = true;
            return;
        }
        self.pulling = true;
        let call = client::call(TABS_SERVICE_INBOUND, self.list_args(), cx);
        cx.spawn(async move |this, cx| {
            let entries = call.wait().await;
            this.update(cx, |this, cx| {
                match entries {
                    Ok(entries) => this.receive(entries, cx),
                    Err(error) => log::error(SCOPE, "inbox failed", Some(&error)),
                }
                this.pulling = false;
                if std::mem::take(&mut this.pull_again) {
                    this.pull(cx);
                }
            })
            .ok();
        })
        .detach();
    }

    fn receive(&mut self, entries: Vec<TabInbound>, cx: &mut Context<Self>) {
        let Some(tabs) = self.tabs.upgrade() else {
            return;
        };
        let mut focused = None;
        for entry in entries {
            if let Some(terminal) = &entry.terminal
                && entry.tab.kind == TERMINAL
            {
                adopt(&entry.tab, terminal, &self.window.key, cx);
            }
            let record = tabs.update(cx, |t, cx| {
                t.receive_tab(entry.tab, entry.incognito, entry.focus, cx)
            });
            if entry.focus {
                focused = Some(record);
            }
        }
        let Some(tab) = focused else { return };
        let module = tabs
            .read(cx)
            .kind(&tab.kind)
            .and_then(|k| k.module())
            .unwrap_or(AUTOMATIONS);
        self.mode.update(cx, |m, cx| m.set_mode(module, cx));
    }
}

fn adopt(tab: &TabRecord, terminal: &TabTerminal, window_key: &str, cx: &mut App) {
    let Ok(state) = serde_json::from_value::<TerminalState>(tab.state.clone()) else {
        log::warn(SCOPE, "unreadable terminal tab", None);
        return;
    };
    let session = TerminalSession {
        tab_id: tab.id.clone(),
        code_repo_id: state.code_repo_id,
        cwd: state.cwd,
        command: state.command,
        status: status_of(&terminal.status),
        exit_code: terminal.exit_code,
        error: (!terminal.error.is_empty()).then(|| terminal.error.clone()),
        shell: terminal.shell.clone(),
    };
    let size = (terminal.cols, terminal.rows);
    TerminalStore::shared(cx).update(cx, |t, cx| {
        t.adopt(session, size, &terminal.snapshot, window_key, false, cx);
    });
}

async fn run_move(
    tabs: &Entity<TabsStore>,
    window_key: String,
    ids: Vec<String>,
    to: MoveTo,
    cx: &mut gpui::AsyncApp,
) -> Result<(), String> {
    if !tabs.update(cx, |t, cx| t.confirm_release(&ids, cx)).await {
        return Ok(());
    }
    // No save may name a tab that is about to leave.
    tabs.update(cx, |t, cx| t.flush_pending(cx)).await;
    let mut entries: Vec<TabInbound> = tabs.read_with(cx, |t, cx| {
        ids.iter()
            .filter_map(|id| {
                let tab = t.serialize_tab(id)?;
                let incognito = t.kind(&tab.kind).is_some_and(|k| k.incognito(id, cx));
                Some(TabInbound {
                    tab,
                    incognito,
                    terminal: None,
                    focus: false,
                })
            })
            .collect()
    });
    if entries.is_empty() {
        return Ok(());
    }
    let terminals: Vec<String> = entries
        .iter()
        .filter(|e| e.tab.kind == TERMINAL)
        .map(|e| e.tab.id.clone())
        .collect();
    let mut held = Vec::new();
    let result = async {
        if !terminals.is_empty() {
            hold(&terminals, &mut entries, &mut held, cx).await?;
        }
        let (target, new_window, drop) = match to {
            MoveTo::NewWindow => (String::new(), true, None),
            MoveTo::Window(key) => (key, false, None),
            MoveTo::Drop(at) => (String::new(), false, Some(at)),
        };
        let args = TabsMoveArgs {
            window_key: window_key.clone(),
            tabs: entries.clone(),
            target,
            new_window,
            drop,
        };
        let call = cx.update(|cx| client::call(TABS_SERVICE_MOVE, (args,), cx));
        call.wait().await.map_err(|e| e.to_string())
    }
    .await;
    let kept = match &result {
        Ok(result) => result.window_key == window_key,
        Err(_) => true,
    };
    // A move that left the tabs here gives every held terminal back.
    if kept {
        if !held.is_empty() {
            let store = cx.update(TerminalStore::shared);
            store.read_with(cx, |t, cx| {
                held.iter().for_each(|id| t.release_move(id, cx));
            });
        }
        return result.map(|_| ());
    }
    if !terminals.is_empty() {
        cx.update(TerminalStore::shared).update(cx, |t, cx| {
            terminals.iter().for_each(|id| t.detach(id, cx));
        });
    }
    let moved: Vec<String> = entries.into_iter().map(|e| e.tab.id).collect();
    let empty = tabs.update(cx, |t, cx| {
        t.drop_tabs(&moved, cx);
        t.tabs().is_empty()
    });
    if empty {
        let args = (TabsListArgs { window_key },);
        let call = cx.update(|cx| client::call(TABS_SERVICE_CLOSE_EMPTY_WINDOW, args, cx));
        call.wait().await.map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Holds every live terminal of the move and gives each entry its screen. `held` collects the
/// ones to release even when a later hold fails.
async fn hold(
    ids: &[String],
    entries: &mut [TabInbound],
    held: &mut Vec<String>,
    cx: &mut gpui::AsyncApp,
) -> Result<(), String> {
    let store = cx.update(TerminalStore::shared);
    let preparing: Vec<_> = ids
        .iter()
        .map(|id| (id, store.update(cx, |t, cx| t.prepare_move(id, cx))))
        .collect();
    let budget = TAB_SNAPSHOT_BYTES.min(MOVE_SNAPSHOT_BYTES / ids.len().max(1));
    let mut failure = None;
    for (id, prepared) in preparing {
        let live = match prepared.await {
            Ok(live) => live,
            Err(error) => {
                failure.get_or_insert(error);
                continue;
            }
        };
        if live {
            held.push(id.clone());
        }
        let payload = store.read_with(cx, |t, _| {
            let session = t.session(id)?;
            let status = t.terminals.move_status(id, live)?;
            let (snapshot, cols, rows) = t.snapshot(id, budget);
            Some(TabTerminal {
                snapshot,
                cols,
                rows,
                status: status_name(status).to_owned(),
                exit_code: session.exit_code,
                error: session.error.clone().unwrap_or_default(),
                shell: session.shell.clone(),
            })
        });
        if let Some(entry) = entries.iter_mut().find(|e| e.tab.id == *id) {
            entry.terminal = payload;
        }
    }
    failure.map_or(Ok(()), Err)
}
