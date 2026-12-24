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

/// The colour name of a task's stored slot.
pub(crate) fn hue_name(slot: i64) -> &'static str {
    const NAMES: [&str; 10] = [
        "red", "teal", "amber", "violet", "blue", "orange", "magenta", "green", "lime", "sky",
    ];
    NAMES[usize::try_from(slot.rem_euclid(10)).unwrap_or_default()]
}

/// The title and hue name a live task's window wears: its own title, else its issue key, else
/// its first branch, else `untitled`. `None` for an archived or unknown task.
pub(crate) fn task_face(
    board: &Board,
    task_id: &str,
    untitled: &str,
) -> Option<(String, &'static str)> {
    let task = board.tasks.iter().find(|t| t.id == task_id)?;
    let first = task.branch_ids.first();
    let branch = board
        .branches
        .iter()
        .find(|b| Some(&b.id) == first)
        .map(|b| b.name.as_str());
    let title = [
        Some(task.title.as_str()),
        task.jira.as_ref().map(|j| j.key.as_str()),
        branch,
    ]
    .into_iter()
    .flatten()
    .find(|text| !text.is_empty())
    .unwrap_or(untitled);
    Some((title.to_owned(), hue_name(task.color)))
}

/// The name a repository shows under: its nickname, else its name.
pub(crate) fn repo_label(repos: &ReposResult, code_repo_id: &str) -> Option<String> {
    let repo = repos
        .repos
        .iter()
        .find(|r| r.code_repo_id == code_repo_id)?;
    [&repo.nickname, &repo.name]
        .into_iter()
        .find(|label| !label.is_empty())
        .cloned()
}
