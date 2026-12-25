//! Starting a script: the tab that already runs it, the run dialog when it asks for something,
//! else a terminal.

use std::collections::HashMap;
use std::collections::HashSet;

use gpui::{App, Entity, Global, Task, Window, WindowId};
use kira_core::actions::{OpenRun, RunAutomation};
use kira_core::layout::LayoutStore;
use kira_core::mode::ModeStore;
use kira_core::runs::is_live;
use kira_core::slices::SliceWindow;
use kira_core::tabs::OpenTab;
use kira_core::tabs::kinds::{SCRIPT_RUN, TERMINAL};
use kira_core::tabs::repo::{OpenTerminal, TerminalLaunch};
use kira_core::tabs::state::{ScriptRunState, TerminalState, to_json};
use kira_core::tabs::store::TabsStore;
use kira_core::terminals::TerminalStore;
use kira_core::terminals::registry::Status;
use kira_query::client;
use kira_query::error::error_text;
use kira_wire::bridge as b;
use kira_wire::model::TabRecord;
use kira_wire::scriptruns::{ResolveDirArgs, Run};
use kira_wire::scripts::CustomScript;

use super::data::Automations;
use super::dialogs::{Dialogs, RunRequest};
use super::vars::{uses_task_vars, vars_used};

const SLOT: &str = "automations";

/// The window a script runs in.
#[derive(Clone)]
pub(crate) struct Win {
    pub(crate) key: String,
    pub(crate) tabs: Entity<TabsStore>,
    pub(crate) mode: Entity<ModeStore>,
    pub(crate) layout: Entity<LayoutStore>,
}

/// The windows' stores, for a routed prompt, which names none.
#[derive(Default)]
struct Windows(HashMap<WindowId, Win>);

impl Global for Windows {}

impl Win {
    pub(crate) fn register(&self, window: &Window, cx: &mut App) {
        let id = window.window_handle().window_id();
        cx.default_global::<Windows>().0.insert(id, self.clone());
    }

    pub(crate) fn current(window: &Window, cx: &App) -> Option<Self> {
        let id = window.window_handle().window_id();
        cx.try_global::<Windows>()?.0.get(&id).cloned()
    }

    pub(crate) fn of(win: &SliceWindow) -> Self {
        Self {
            key: win.key.clone(),
            tabs: win.stores.tabs.clone(),
            mode: win.stores.mode.clone(),
            layout: win.stores.layout.clone(),
        }
    }

    pub(crate) fn show_automations(&self, cx: &mut App) {
        self.mode.update(cx, |mode, cx| mode.set_mode(SLOT, cx));
    }
}

/// One tab per key: the script and the ADE task and branch it runs for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct TabKey {
    pub(crate) script_id: String,
    pub(crate) task_id: String,
    pub(crate) branch_id: String,
}

impl TabKey {
    pub(crate) fn script(id: &str) -> Self {
        Self {
            script_id: id.to_owned(),
            ..Self::default()
        }
    }

    pub(crate) fn of(run: &Run) -> Self {
        Self {
            script_id: run.script_id.clone(),
            task_id: run.task_id.clone(),
            branch_id: run.branch_id.clone(),
        }
    }
}

fn terminal_state(tab: &TabRecord) -> Option<TerminalState> {
    serde_json::from_value(tab.state.clone()).ok()
}

pub(crate) fn run_state(tab: &TabRecord) -> Option<ScriptRunState> {
    serde_json::from_value(tab.state.clone()).ok()
}

fn tab_key(tab: &TabRecord) -> Option<TabKey> {
    let key = match tab.kind.as_str() {
        TERMINAL => {
            let s = terminal_state(tab).filter(|s| s.launch_kind == "script")?;
            TabKey {
                script_id: s.script_id,
                task_id: s.task_id,
                branch_id: s.branch_id,
            }
        }
        SCRIPT_RUN => {
            let s = run_state(tab)?;
            TabKey {
                script_id: s.script_id,
                task_id: s.task_id,
                branch_id: s.branch_id,
            }
        }
        _ => return None,
    };
    (!key.script_id.is_empty()).then_some(key)
}

/// A terminal with an unended session and unfinished run, or a run still running or waiting.
fn live_tab(tab: &TabRecord, runs: &[Run], terminals: &TerminalStore) -> bool {
    if tab.kind == TERMINAL {
        let ended = terminals
            .terminals
            .session(&tab.id)
            .is_some_and(|s| matches!(s.status, Status::Exited | Status::Failed));
        return !ended
            && runs
                .iter()
                .find(|r| r.terminal_id == tab.id)
                .is_none_or(is_live);
    }
    run_state(tab).is_some_and(|s| runs.iter().any(|r| r.id == s.run_id && is_live(r)))
}

/// The live tab of `key` to focus, and the finished one a new run replaces.
fn pick(win: &Win, key: &TabKey, cx: &mut App) -> (Option<String>, Option<String>) {
    let store = Automations::of(cx);
    let terminals = TerminalStore::shared(cx);
    let runs = store.read(cx).runs();
    let terminals = terminals.read(cx);
    let (mut focus, mut replace) = (None, None);
    for tab in win.tabs.read(cx).tabs_for_workspace(SLOT) {
        if tab_key(tab).as_ref() != Some(key) {
            continue;
        }
        let slot = if live_tab(tab, runs, terminals) {
            &mut focus
        } else {
            &mut replace
        };
        slot.get_or_insert_with(|| tab.id.clone());
    }
    (focus, replace)
}

/// The scripts with a live tab of their own, reading each tab's state once.
pub(crate) fn live_scripts(win: &Win, cx: &mut App) -> HashSet<String> {
    let store = Automations::of(cx);
    let terminals = TerminalStore::shared(cx);
    let runs = store.read(cx).runs();
    let terminals = terminals.read(cx);
    win.tabs
        .read(cx)
        .tabs_for_workspace(SLOT)
        .into_iter()
        .filter_map(|tab| {
            let key = tab_key(tab)?;
            (key == TabKey::script(&key.script_id) && live_tab(tab, runs, terminals))
                .then_some(key.script_id)
        })
        .collect()
}

/// Focuses the live tab of `key`; `false` when none is live.
pub(crate) fn focus_live(win: &Win, key: &TabKey, cx: &mut App) -> bool {
    let Some(id) = pick(win, key, cx).0 else {
        return false;
    };
    win.show_automations(cx);
    win.tabs.update(cx, |tabs, cx| tabs.activate(&id, cx));
    true
}

/// Opens a run's tab: the one already showing it, else replacing the key's finished tab.
pub(crate) fn open_run(win: &Win, key: &TabKey, run_id: &str, label: &str, cx: &mut App) {
    let shown = win
        .tabs
        .read(cx)
        .tabs()
        .iter()
        .find(|t| t.kind == SCRIPT_RUN && run_state(t).is_some_and(|s| s.run_id == run_id))
        .map(|t| t.id.clone());
    if let Some(id) = shown {
        win.tabs.update(cx, |tabs, cx| tabs.activate(&id, cx));
        return;
    }
    let replace = pick(win, key, cx).1;
    let state = ScriptRunState {
        run_id: run_id.to_owned(),
        label: label.to_owned(),
        script_id: key.script_id.clone(),
        task_id: key.task_id.clone(),
        branch_id: key.branch_id.clone(),
    };
    win.tabs.update(cx, |tabs, cx| {
        tabs.open(
            OpenTab {
                kind: SCRIPT_RUN.into(),
                path: run_id.to_owned(),
                state: to_json(&state),
                workspace_id: Some(SLOT.into()),
                replace,
                ..OpenTab::default()
            },
            cx,
        )
    });
}

/// Serves "show this run", from the Operations panel and toasts.
pub(crate) fn open_listed_run(win: &Win, open: &OpenRun, cx: &mut App) {
    let store = Automations::of(cx);
    let key = store
        .read(cx)
        .runs()
        .iter()
        .find(|r| r.id == open.run_id)
        .map(TabKey::of)
        .unwrap_or_default();
    win.show_automations(cx);
    open_run(win, &key, &open.run_id, &open.label, cx);
}

/// Serves "run a script" on an ADE task: the run dialog, after its live tab when no values are given.
pub(crate) fn run_for_task(win: &Win, run: RunAutomation, cx: &mut App) {
    let key = TabKey {
        script_id: run.script_id,
        task_id: run.task_id,
        branch_id: run.branch_id,
    };
    if run.prefill.is_none() && focus_live(win, &key, cx) {
        return;
    }
    let request = RunRequest {
        task_id: key.task_id,
        branch_id: key.branch_id,
        prefill: run.prefill.into_iter().flatten().collect(),
        ..RunRequest::script(&key.script_id)
    };
    Dialogs::of(&win.key, cx).update(cx, |d, cx| d.open_run(request, cx));
}

/// The terminal tab of a script, whose command the backend runs in its resolved folder.
/// The id of the opened tab.
pub(crate) fn open_terminal(
    win: &Win,
    cwd: String,
    launch: TerminalLaunch,
    cx: &mut App,
) -> String {
    let key = TabKey {
        script_id: launch.script_id.clone(),
        task_id: launch.task_id.clone(),
        branch_id: launch.branch_id.clone(),
    };
    let open = OpenTerminal {
        workspace_id: SLOT.into(),
        cwd,
        replace: pick(win, &key, cx).1,
        launch: Some(launch),
        ..OpenTerminal::default()
    };
    win.tabs
        .update(cx, |tabs, cx| tabs.open_terminal(open, cx).id)
}

/// Starts `script`. The error is the folder's blocker or the failed call.
pub(crate) fn run_script(
    win: &Win,
    script: &CustomScript,
    request: RunRequest,
    cx: &mut App,
) -> Task<Result<(), String>> {
    let key = TabKey {
        script_id: script.id.clone(),
        task_id: request.task_id.clone(),
        branch_id: request.branch_id.clone(),
    };
    if focus_live(win, &key, cx) {
        return Task::ready(Ok(()));
    }
    let running = Automations::of(cx)
        .read(cx)
        .runs()
        .iter()
        .find(|r| r.state == "running" && r.kind == "smart" && TabKey::of(r) == key)
        .map(|r| r.id.clone());
    if let Some(run_id) = running {
        open_run(win, &key, &run_id, &script.name, cx);
        return Task::ready(Ok(()));
    }
    let asks = script.kind == "smart"
        || !script.params.is_empty()
        || uses_task_vars(&vars_used(&script.command))
        || !request.task_id.is_empty();
    if asks {
        Dialogs::of(&win.key, cx).update(cx, |d, cx| d.open_run(request, cx));
        return Task::ready(Ok(()));
    }
    let call = client::call(
        b::SCRIPT_RUNS_SERVICE_RESOLVE_DIR,
        (ResolveDirArgs {
            script_id: script.id.clone(),
        },),
        cx,
    );
    let (win, script) = (win.clone(), script.clone());
    cx.spawn(async move |cx| {
        let dir = call.wait().await.map_err(|e| error_text(&e))?;
        if !dir.blocker.is_empty() {
            return Err(dir.blocker);
        }
        cx.update(|cx| {
            let launch = TerminalLaunch {
                command: script.command,
                label: script.name,
                color: Some(script.color),
                kind: Some("script".into()),
                script_id: script.id,
                task_id: key.task_id,
                branch_id: key.branch_id,
                ..TerminalLaunch::default()
            };
            open_terminal(&win, dir.path, launch, cx);
        });
        Ok(())
    })
}
