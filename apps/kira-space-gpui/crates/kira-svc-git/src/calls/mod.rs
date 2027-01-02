//! The `GitService` calls, one typed method line each. A request is checked before its repository
//! is looked up.

use kira_service::Registry;

mod detail;
pub(crate) mod graph;
mod ops;
mod refs;
mod remote;
mod repo;
mod search;
mod settings;
mod stash;
mod worktree;

pub(crate) fn register(to: &mut Registry) {
    repo::register(to);
    graph::register(to);
    search::register(to);
    refs::register(to);
    detail::register(to);
    stash::register(to);
    worktree::register(to);
    ops::register(to);
    remote::register(to);
    settings::register(to);
}
