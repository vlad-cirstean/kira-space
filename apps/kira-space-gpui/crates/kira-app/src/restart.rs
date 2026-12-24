//! What the app drops and reads again once the backend was replaced: its processes are gone, and
//! so is what it held only in memory.

use std::collections::BTreeSet;
use std::time::Duration;

use gpui::{App, BorrowAppContext as _, Global};
use kira_backend::relay::{REOPENED, RESTARTED};
use kira_core::tabs::access::TabStores;
use kira_core::tabs::buffers::FileBuffers;
use kira_core::terminals::TerminalStore;
use kira_core::text::t;
use kira_core::view::toasts::toast_error;
use kira_core::windows::{WindowRole, Windows};
use kira_i18n::messages::catalog::space;
use kira_query::hub;

/// How long a backend has to ask for a window it restores, before that window is closed without
/// being asked for.
const REOPEN_WAIT: Duration = Duration::from_secs(10);

/// Windows to close: what they show lived in the backend that died.
#[derive(Default)]
struct Doomed(BTreeSet<String>);

impl Global for Doomed {}

pub(crate) fn watch(cx: &mut App) {
    cx.set_global(Doomed::default());
    hub::subscribe(RESTARTED, cx, |_, cx| restarted(cx)).detach();
    // Closed only now: a window closed before the backend asked for it would be opened anew.
    hub::subscribe(REOPENED, cx, |push, cx| {
        if let Ok(key) = push.payload
            && cx.update_global(|doomed: &mut Doomed, _| doomed.0.remove(&key))
        {
            close(&key, cx);
        }
    })
    .detach();
}

fn restarted(cx: &mut App) {
    // Terminals first, so no view asks for a dead one.
    if let Some(store) = TerminalStore::try_shared(cx) {
        let message = t(cx, space::BACKEND_RESTART_TERMINAL_ERROR, &[]);
        store.update(cx, |store, cx| store.end_all(&message, cx));
    }
    hub::resync(cx);

    let mut doomed = BTreeSet::new();
    let mut popups = Vec::new();
    for key in Windows::keys(cx) {
        match Windows::role(&key, cx) {
            // A popup has no stored row: no backend asks for it again.
            Some(WindowRole::Capture) => popups.push(key),
            Some(WindowRole::OpenedFiles | WindowRole::TaskFiles) if !unsaved(&key, cx) => {
                doomed.insert(key);
            }
            _ => {}
        }
    }
    let title = if doomed.is_empty() && popups.is_empty() {
        space::BACKEND_RESTART_RESTARTED_TITLE
    } else {
        space::BACKEND_RESTART_WINDOWS_CLOSED_BODY
    };
    if let Some(window) = toast_window(&doomed, &popups, cx) {
        let title = t(cx, title, &[]);
        toast_error(window, title, cx);
    }
    for key in popups {
        close(&key, cx);
    }
    cx.global_mut::<Doomed>().0 = doomed;
    // A backend that restores none of them never asks.
    cx.spawn(async move |cx| {
        cx.background_executor().timer(REOPEN_WAIT).await;
        cx.update(|cx| {
            for key in std::mem::take(&mut cx.global_mut::<Doomed>().0) {
                close(&key, cx);
            }
        });
    })
    .detach();
}

/// The one window that says it: the active one if it stays, else the first that does.
fn toast_window(doomed: &BTreeSet<String>, popups: &[String], cx: &App) -> Option<gpui::WindowId> {
    let staying: Vec<_> = Windows::keys(cx)
        .into_iter()
        .filter(|key| !doomed.contains(key) && !popups.contains(key))
        .filter_map(|key| Windows::handle(&key, cx))
        .map(|handle| handle.window_id())
        .collect();
    let active = cx.active_window().map(|handle| handle.window_id());
    active
        .filter(|active| staying.contains(active))
        .or_else(|| staying.first().copied())
}

/// Closing would lose the edit the restart was meant to keep.
fn unsaved(key: &str, cx: &mut App) -> bool {
    let buffers = FileBuffers::shared(cx);
    let Some(tabs) = TabStores::store(key, cx) else {
        return false;
    };
    let buffers = buffers.read(cx);
    tabs.read(cx)
        .tabs()
        .iter()
        .any(|tab| buffers.is_dirty(&tab.id))
}

fn close(key: &str, cx: &mut App) {
    if unsaved(key, cx) {
        return;
    }
    if let Some(handle) = Windows::handle(key, cx) {
        handle
            .update(cx, |_, window, _| window.remove_window())
            .ok();
    }
}
