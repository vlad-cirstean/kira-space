//! Repositories: the commit graph and git state views.

// Declared ahead of their first use: Cargo denies an unused dependency.
use async_channel as _;
use kira_query as _;
use serde as _;

mod badges;
mod chrome;
mod columns;
mod list;
mod refs_popover;
mod repo_list;
mod repo_settings;
mod search_box;
mod view;

use std::rc::Rc;

use gpui::{AnyView, App, AppContext as _, Window};
use kira_core::slices::{ModuleDef, Slice, SliceWindow};
use kira_core::tabs::kinds::REPO_GRAPH;
use kira_core::workspace::RepoRelease;
use kira_git_state::session::SessionRelease;
use kira_i18n::messages::catalog::common;
use kira_wire::model::TabRecord;

pub struct GitSlice;

impl Slice for GitSlice {
    fn name(&self) -> &'static str {
        "git"
    }

    fn tab_view(
        &self,
        tab: &TabRecord,
        win: &SliceWindow,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<AnyView> {
        if tab.kind != REPO_GRAPH {
            return None;
        }
        let tabs = win.stores.tabs.clone();
        let layout = win.stores.layout.clone();
        view::RepoGraphView::new(tab, &win.key, tabs, layout, window, cx).map(Into::into)
    }

    fn modules(&self) -> Vec<ModuleDef> {
        let mut module = ModuleDef::new("git", common::MODULE_GIT_LABEL, "source-control");
        module.panel = Some(Rc::new(|win: &SliceWindow, _, cx: &mut App| {
            cx.new(|cx| repo_list::RepoList::new(win, cx)).into()
        }));
        vec![module]
    }

    fn repo_release(&self) -> Option<Rc<dyn RepoRelease>> {
        Some(Rc::new(SessionRelease))
    }
}
