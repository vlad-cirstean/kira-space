//! Go to file from a review diff: paths resolve in the branch's worktree, and a live file opens in
//! that branch's Files window.

use gpui::{App, EntityId};
use kira_git_state::host::{GoToRoute, route_go_to_file};
use kira_query::client;
use kira_wire::adewire::{FilesWindowArgs, ReviewWindowTarget, TaskFileGoToTargetArgs};
use kira_wire::bridge::{
    ADE_TASK_SERVICE_OPEN_FILES_WINDOW, ADE_TASK_SERVICE_TASK_FILE_GO_TO_TARGET,
};

pub(super) fn set(tabs: EntityId, target: &ReviewWindowTarget, cx: &mut App) {
    let (resolving, opening) = (target.branch_id.clone(), target.branch_id.clone());
    let route = GoToRoute {
        git_repo_id: target.git_repo_id.clone(),
        resolve: Box::new(move |rev, path, cx| {
            let args = TaskFileGoToTargetArgs {
                branch_id: resolving.clone(),
                rev: rev.to_owned(),
                path: path.to_owned(),
            };
            client::call(ADE_TASK_SERVICE_TASK_FILE_GO_TO_TARGET, (args,), cx)
        }),
        open_live: Box::new(move |path, line, cx| {
            let args = FilesWindowArgs {
                branch_id: opening.clone(),
                path: path.to_owned(),
                line,
            };
            client::call(ADE_TASK_SERVICE_OPEN_FILES_WINDOW, (args,), cx)
        }),
    };
    route_go_to_file(tabs, Some(route), cx);
}

pub(super) fn clear(tabs: EntityId, cx: &mut App) {
    route_go_to_file(tabs, None, cx);
}
