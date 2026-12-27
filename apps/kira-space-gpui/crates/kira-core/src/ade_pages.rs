//! What other slices ask of the ADE pages, and what they put into them.

use std::collections::HashMap;
use std::rc::Rc;

use gpui::{AnyView, App, BorrowAppContext as _, Global, Window};

/// A request per window to show the Repositories page, on a repo when named.
#[derive(Default)]
pub struct ReposAsk(HashMap<String, Option<String>>);

impl Global for ReposAsk {}

impl ReposAsk {
    pub fn ask(window_key: String, repo_id: Option<String>, cx: &mut App) {
        cx.default_global::<Self>().0.insert(window_key, repo_id);
    }

    pub fn take(window_key: &str, cx: &mut App) -> Option<Option<String>> {
        // Writing the global wakes its observers, which take again: only write with an ask.
        cx.try_global::<Self>()
            .is_some_and(|asks| asks.0.contains_key(window_key))
            .then(|| cx.update_global::<Self, _>(|asks, _| asks.0.remove(window_key)))
            .flatten()
    }
}

/// The settings file of one repo: its `path`, or the `file` of one that configures no repo.
pub struct RepoFileRef {
    pub path: String,
    pub file: String,
}

pub struct RepoFileView {
    pub view: AnyView,
    /// Unsaved edits: leaving the page asks first.
    pub dirty: Rc<dyn Fn(&App) -> bool>,
    /// A save was refused: the message sits at the editor's foot.
    pub failed: Rc<dyn Fn(&App) -> bool>,
}

type BuildRepoFile = dyn Fn(RepoFileRef, &mut Window, &mut App) -> RepoFileView;

/// The editor the Repositories page shows under a repo, given by the slice that owns it.
pub struct RepoFileSlot(pub Rc<BuildRepoFile>);

impl Global for RepoFileSlot {}
