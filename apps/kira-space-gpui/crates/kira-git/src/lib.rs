//! Repositories: the commit graph and git state views.

// Declared ahead of their first use: Cargo denies an unused dependency.
use kira_markdown as _;

mod badges;
mod chrome;
mod columns;
mod detail_pane;
mod dialogs;
mod diff_tab;
mod file_tab;
mod force_push;
mod list;
mod local_pane;
mod name_dialog;
mod pane;
mod prompts;
mod ref_menu;
mod refs_popover;
mod repo_list;
mod repo_rows;
mod repo_settings;
mod review;
mod review_comments_pane;
mod review_commits;
mod review_files_pane;
mod review_pane;
mod review_working;
mod search_box;
mod start;
mod stash_dialog;
mod toolbar;
mod view;
mod worktree_dialog;

use std::collections::HashMap;
use std::rc::Rc;

use gpui::{AnyView, App, AppContext as _, Global, Window, WindowId};
use kira_core::commands::Registration;
use kira_core::log;
use kira_core::slices::{ModuleDef, Slice, SliceWindow};
use kira_core::tabs::kinds::{LOCAL_FILE, REPO_DIFF, REPO_FILE, REPO_GRAPH, REPO_MULTI_DIFF};
use kira_core::workspace::RepoRelease;
use kira_git_state::client::GitWindow;
use kira_git_state::session::{SessionRelease, forget_window};
use kira_i18n::messages::catalog::common;
use kira_wire::model::TabRecord;

/// The web's icon edge in rows and view heads; the icon box's own is larger.
pub(crate) const ICON: f32 = 13.0;
/// The web's edge for a row's trailing state glyphs.
pub(crate) const ICON_SM: f32 = 12.0;

pub struct GitSlice;

/// The windows that hold git state, by the key it is kept under.
#[derive(Default)]
struct Held(HashMap<WindowId, String>);

impl Global for Held {}

/// Drops the window's git state when it closes.
fn hold_window(key: &str, window: &Window, cx: &mut App) {
    if !cx.has_global::<Held>() {
        cx.set_global(Held::default());
        cx.on_window_closed(|cx, id| {
            if let Some(key) = cx.global_mut::<Held>().0.remove(&id) {
                forget_window(&key, cx);
            }
        })
        .detach();
    }
    let id = window.window_handle().window_id();
    cx.global_mut::<Held>().0.insert(id, key.to_owned());
}

impl Slice for GitSlice {
    fn name(&self) -> &'static str {
        "git"
    }

    fn register_commands(
        &self,
        win: &SliceWindow,
        window: &mut Window,
        cx: &mut App,
    ) -> Vec<Registration> {
        // At window start: the backend drops what an earlier load left held, before any git view.
        hold_window(&win.key, window, cx);
        review_pane::provide(cx);
        let ready = GitWindow::of(&win.key, cx).update(cx, |git, cx| git.when_ready(cx));
        cx.spawn(async move |_| {
            if let Err(error) = ready.await {
                log::error("git", "window reset failed", Some(&error));
            }
        })
        .detach();
        Vec::new()
    }

    fn tab_view(
        &self,
        tab: &TabRecord,
        win: &SliceWindow,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<AnyView> {
        if tab.kind == REPO_FILE || tab.kind == LOCAL_FILE {
            hold_window(&win.key, window, cx);
            let tabs = win.stores.tabs.clone();
            return file_tab::FileTab::new(tab, &win.key, tabs, window, cx).map(Into::into);
        }
        if tab.kind == REPO_DIFF || tab.kind == REPO_MULTI_DIFF {
            hold_window(&win.key, window, cx);
            let tabs = win.stores.tabs.clone();
            return diff_tab::view(tab, &win.key, tabs, window, cx);
        }
        if tab.kind != REPO_GRAPH {
            return None;
        }
        hold_window(&win.key, window, cx);
        let tabs = win.stores.tabs.clone();
        let layout = win.stores.layout.clone();
        view::RepoGraphView::new(tab, &win.key, tabs, layout, window, cx).map(Into::into)
    }

    fn modules(&self) -> Vec<ModuleDef> {
        let mut module = ModuleDef::new("git", common::MODULE_GIT_LABEL, "source-control");
        module.panel = Some(Rc::new(|win: &SliceWindow, window, cx: &mut App| {
            hold_window(&win.key, window, cx);
            cx.new(|cx| repo_list::RepoList::new(win, window, cx))
                .into()
        }));
        module.start = Some(Rc::new(|win: &SliceWindow, _, cx: &mut App| {
            cx.new(|_| start::GitStart::new(win)).into()
        }));
        vec![module]
    }

    fn repo_release(&self) -> Option<Rc<dyn RepoRelease>> {
        Some(Rc::new(SessionRelease))
    }
}
