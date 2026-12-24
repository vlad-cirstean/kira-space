//! What the app drops and reads again once the backend was replaced: its processes are gone, and
//! so is what it held only in memory.

use std::collections::BTreeSet;
use std::time::Duration;

use gpui::{App, BorrowAppContext as _, Global, Task};
use kira_backend::CallError;
use kira_backend::relay::{QUIT_HELD, REOPENED, RESTARTED};
use kira_core::log;
use kira_core::tabs::access::TabStores;
use kira_core::tabs::kinds::LOCAL_FILE;
use kira_core::terminals::TerminalStore;
use kira_core::text::t;
use kira_core::view::toasts::toast_error;
use kira_core::windows::{WindowRole, Windows};
use kira_i18n::messages::catalog::space;
use kira_query::hub;

use crate::{unsaved, window};

/// How long a backend has to ask for a window it restores, before that window is closed without
/// being asked for.
const REOPEN_WAIT: Duration = Duration::from_secs(10);

/// Windows to close: what they show lived in the backend that died.
#[derive(Default)]
struct Doomed {
    keys: BTreeSet<String>,
    /// Closes what was not asked for. A later restart drops it with its own wait.
    _expiry: Option<Task<()>>,
}

impl Global for Doomed {}

pub(crate) fn watch(cx: &mut App) {
    cx.set_global(Doomed::default());
    hub::subscribe(RESTARTED, cx, |_, cx| restarted(cx)).detach();
    hub::subscribe(QUIT_HELD, cx, |_, cx| quit_held(cx)).detach();
    // Closed only now: a window closed before the backend asked for it would be opened anew.
    hub::subscribe(REOPENED, cx, |push, cx| {
        if let Ok(key) = push.payload
            && cx.update_global(|doomed: &mut Doomed, _| doomed.keys.remove(&key))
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
            Some(WindowRole::OpenedFiles | WindowRole::TaskFiles) if !dirty(&key, cx) => {
                doomed.insert(key);
            }
            // Kept for its edits, but the backend no longer lets a loose file be written.
            Some(WindowRole::OpenedFiles) if loose_dirty(&key, cx) => warn_unsaveable(&key, cx),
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
    // A backend that restores none of them never asks.
    let expiry = cx.spawn(async move |cx| {
        cx.background_executor().timer(REOPEN_WAIT).await;
        cx.update(|cx| {
            for key in std::mem::take(&mut cx.global_mut::<Doomed>().keys) {
                close(&key, cx);
            }
        });
    });
    *cx.global_mut::<Doomed>() = Doomed {
        keys: doomed,
        _expiry: Some(expiry),
    };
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
fn dirty(key: &str, cx: &mut App) -> bool {
    !unsaved::dirty_tabs(key, cx).is_empty()
}

fn loose_dirty(key: &str, cx: &mut App) -> bool {
    let dirty = unsaved::dirty_tabs(key, cx);
    TabStores::store(key, cx).is_some_and(|tabs| {
        let tabs = tabs.read(cx);
        dirty
            .iter()
            .any(|id| tabs.tab(id).is_some_and(|tab| tab.kind == LOCAL_FILE))
    })
}

fn warn_unsaveable(key: &str, cx: &mut App) {
    if let Some(handle) = Windows::handle(key, cx) {
        let words = t(cx, space::BACKEND_RESTART_OPENED_UNSAVED_BODY, &[]);
        toast_error(handle.window_id(), words, cx);
    }
}

/// A quit asked for during the outage: the new backend hears what is unsaved first, so it asks.
fn quit_held(cx: &mut App) {
    let calls: Vec<_> = Windows::keys(cx)
        .into_iter()
        .filter_map(|key| {
            let count = unsaved::dirty_tabs(&key, cx).len();
            (count > 0).then(|| unsaved::report(&key, count, cx))
        })
        .collect();
    cx.spawn(async move |cx| {
        for call in calls {
            match call.await {
                // A backend that died again holds the quit anew.
                Ok(()) | Err(CallError::BackendGone(_)) => {}
                Err(error) => {
                    // Quitting on a count the shell does not have would lose the edits.
                    log::error("window", "cannot report unsaved files", Some(&error));
                    return;
                }
            }
        }
        cx.update(window::quit);
    })
    .detach();
}

fn close(key: &str, cx: &mut App) {
    if dirty(key, cx) {
        return;
    }
    if let Some(handle) = Windows::handle(key, cx) {
        handle
            .update(cx, |_, window, _| window.remove_window())
            .ok();
    }
}
