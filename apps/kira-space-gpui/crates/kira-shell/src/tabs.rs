//! The space app's tab kinds, the answers they need from the stores, and the terminal tab's view.

use std::rc::Rc;

use gpui::{AnyView, App, AppContext as _, SharedString, Subscription, Window};
use kira_core::repos::CodeRepos;
use kira_core::runs::RunList;
use kira_core::slices::SliceWindow;
use kira_core::stores::Shared;
use kira_core::tabs::Redraw;
use kira_core::tabs::buffers::FileBuffers;
use kira_core::tabs::kinds::{RunState, SpaceTabHooks, TERMINAL};
use kira_core::tabs::state::TerminalState;
use kira_core::terminals::{Launch, Status, TerminalStore};
use kira_terminal::TerminalView;
use kira_wire::model::TabRecord;

use crate::prepared_bar::PreparedTerminal;

pub(crate) struct Hooks;

impl SpaceTabHooks for Hooks {
    fn repo_name(&self, repo_id: &str, cx: &App) -> Option<SharedString> {
        let repos = Shared::<CodeRepos>::try_get(cx)?;
        let name = repos.read(cx).record(repo_id)?.name.clone();
        Some(name.into())
    }

    fn repo_colour(&self, repo_id: &str, cx: &App) -> Option<SharedString> {
        let repos = Shared::<CodeRepos>::try_get(cx)?;
        let repos = repos.read(cx);
        repos.record(repo_id)?;
        Some(repos.anchor_color_of(repo_id).to_owned().into())
    }

    fn session_status(&self, tab_id: &str, cx: &App) -> Option<(Status, Option<i64>)> {
        let terminals = Shared::<TerminalStore>::try_get(cx)?;
        let session = terminals.read(cx).session(tab_id)?;
        Some((session.status, session.exit_code))
    }

    fn run_state(&self, run_id: &str, cx: &App) -> Option<RunState> {
        RunList::try_shared(cx)?.read(cx).state_of(run_id, cx)
    }

    fn watch(&self, redraw: Redraw, cx: &mut App) -> Vec<Subscription> {
        let mut subscriptions = Vec::new();
        if let Some(repos) = Shared::<CodeRepos>::try_get(cx) {
            let redraw = redraw.clone();
            subscriptions.push(cx.observe(&repos, move |_, cx| redraw(cx)));
        }
        let runs = RunList::shared(cx);
        subscriptions.push(cx.observe(&runs, {
            let redraw = redraw.clone();
            move |_, cx| redraw(cx)
        }));
        let terminals = TerminalStore::shared(cx);
        subscriptions.push(cx.observe(&terminals, {
            let redraw = redraw.clone();
            move |_, cx| redraw(cx)
        }));
        let buffers = FileBuffers::shared(cx);
        subscriptions.push(cx.observe(&buffers, move |_, cx| redraw(cx)));
        subscriptions
    }

    fn file_dirty(&self, tab_id: &str, cx: &App) -> bool {
        Shared::<FileBuffers>::try_get(cx).is_some_and(|b| b.read(cx).is_dirty(tab_id))
    }

    fn drop_file(&self, tab_id: &str, cx: &mut App) {
        FileBuffers::shared(cx).update(cx, |b, cx| b.drop_tab(tab_id, cx));
    }

    fn drop_terminal(&self, tab_id: &str, cx: &mut App) {
        TerminalStore::shared(cx).update(cx, |store, cx| store.close(tab_id, cx));
    }
}

/// A terminal tab: the view starts the launch at its first layout when no session exists.
pub(crate) fn terminal_view(
    tab: &TabRecord,
    win: &SliceWindow,
    window: &mut Window,
    cx: &mut App,
) -> Option<AnyView> {
    if tab.kind != TERMINAL {
        return None;
    }
    let state: TerminalState = serde_json::from_value(tab.state.clone()).ok()?;
    let view = TerminalView::new(tab.id.clone(), cx);
    let launch = Launch {
        tab_id: tab.id.clone(),
        code_repo_id: state.code_repo_id,
        cwd: state.cwd,
        cols: 0,
        rows: 0,
        window_key: win.key.clone(),
        command: state.command,
        launch_kind: state.launch_kind,
        script_id: state.script_id,
        launch_token: state.launch_token,
    };
    view.update(cx, |view, _| view.set_launch(launch));
    if state.prepared.is_empty() {
        return Some(view.into());
    }
    let id = tab.id.clone();
    Some(
        cx.new(|cx| PreparedTerminal::new(id, win, view, window, cx))
            .into(),
    )
}

pub(crate) fn hooks() -> Rc<dyn SpaceTabHooks> {
    Rc::new(Hooks)
}
