//! What the review window reads: its target, the board behind its title and the repository names.

use gpui::App;
use kira_query::client::Keep;
use kira_query::key::Key;
use kira_query::query::Query;
use kira_wire::adewire::{Board, ReposResult, ReviewWindowTarget, WindowKeyArgs};
use kira_wire::bridge::{
    ADE_TASK_SERVICE_BOARD, ADE_TASK_SERVICE_REPOS, ADE_TASK_SERVICE_REVIEW_WINDOW_TARGET,
};

fn window(window_key: &str) -> WindowKeyArgs {
    WindowKeyArgs {
        window_key: window_key.to_owned(),
    }
}

/// The branch a review window compares; the backend computes it again per call.
pub(crate) fn review_target(
    window_key: &str,
    cx: &mut App,
) -> Result<Query<Option<ReviewWindowTarget>>, serde_json::Error> {
    let key = Key::new(
        ADE_TASK_SERVICE_REVIEW_WINDOW_TARGET,
        &(window(window_key),),
    )?;
    Ok(Query::new(&key, Keep::Idle, cx))
}

pub(crate) fn board(cx: &mut App) -> Result<Query<Board>, serde_json::Error> {
    let key = Key::new(ADE_TASK_SERVICE_BOARD, &[])?;
    Ok(Query::new(&key, Keep::Idle, cx))
}

pub(crate) fn repos(cx: &mut App) -> Result<Query<ReposResult>, serde_json::Error> {
    let key = Key::new(ADE_TASK_SERVICE_REPOS, &[])?;
    Ok(Query::new(&key, Keep::Idle, cx))
}
