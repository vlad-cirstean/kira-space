//! What the graph says aloud: operations, loads and reveals, and the notice a failure leaves.

use gpui::App;
use kira_core::clock::Clock;
use kira_core::text::short_sha;
use kira_core::text::t;
use kira_i18n::Arg;
use kira_i18n::format::{self, join_sentences};
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::{common, git};
use kira_wire::porcelain::StashEntry;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpAction {
    Checkout,
    Stash,
    StashPop,
    StashApply,
    DropStash,
    StashBranch,
    CreateWorktree,
    RemoveWorktree,
    CreateBranch,
    DeleteBranch,
    RenameBranch,
    CreateTag,
    DeleteTag,
    PushTag,
    DeleteRemoteTag,
    Fetch,
    Pull,
    Push,
    ForcePush,
}

impl OpAction {
    fn failed_title(self) -> Message {
        match self {
            Self::Checkout => git::OP_FAILED_CHECKOUT_ERROR,
            Self::Stash => git::OP_FAILED_STASH_ERROR,
            Self::StashPop => git::OP_FAILED_STASH_POP_ERROR,
            Self::StashApply => git::OP_FAILED_STASH_APPLY_ERROR,
            Self::DropStash => git::OP_FAILED_DROP_STASH_ERROR,
            Self::StashBranch => git::OP_FAILED_STASH_BRANCH_ERROR,
            Self::CreateWorktree => git::OP_FAILED_CREATE_WORKTREE_ERROR,
            Self::RemoveWorktree => git::OP_FAILED_REMOVE_WORKTREE_ERROR,
            Self::CreateBranch => git::OP_FAILED_CREATE_BRANCH_ERROR,
            Self::DeleteBranch => git::OP_FAILED_DELETE_BRANCH_ERROR,
            Self::RenameBranch => git::OP_FAILED_RENAME_BRANCH_ERROR,
            Self::CreateTag => git::OP_FAILED_CREATE_TAG_ERROR,
            Self::DeleteTag => git::OP_FAILED_DELETE_TAG_ERROR,
            Self::PushTag => git::OP_FAILED_PUSH_TAG_ERROR,
            Self::DeleteRemoteTag => git::OP_FAILED_DELETE_REMOTE_TAG_ERROR,
            Self::Fetch => git::OP_FAILED_FETCH_ERROR,
            Self::Pull => git::OP_FAILED_PULL_ERROR,
            Self::Push => git::OP_FAILED_PUSH_ERROR,
            Self::ForcePush => git::OP_FAILED_FORCE_PUSH_ERROR,
        }
    }
}

/// An operation's error, from either result shape.
#[derive(Clone, Debug)]
pub struct OpFailure {
    pub kind: String,
    pub message: String,
    pub remote_message: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FailureNotice {
    pub title: String,
    pub detail: Option<String>,
    pub hint: Message,
    /// The failure is also in the backend's log.
    pub logged: bool,
}

fn reason(kind: &str) -> Message {
    match kind {
        "AuthFailed" => git::OP_REASON_AUTH_FAILED_ERROR,
        "NonFastForward" => git::OP_REASON_NON_FAST_FORWARD_ERROR,
        "Conflict" => git::OP_REASON_CONFLICT_ERROR,
        "DirtyWorktree" => git::OP_REASON_DIRTY_WORKTREE_ERROR,
        "UntrackedWouldBeOverwritten" => git::OP_REASON_UNTRACKED_WOULD_BE_OVERWRITTEN_ERROR,
        "LockHeld" => git::OP_REASON_LOCK_HELD_ERROR,
        "NotFound" => git::OP_REASON_NOT_FOUND_ERROR,
        "AlreadyExists" => git::OP_REASON_ALREADY_EXISTS_ERROR,
        "NotFullyMerged" => git::OP_REASON_NOT_FULLY_MERGED_ERROR,
        "WorktreeConflict" => git::OP_REASON_WORKTREE_CONFLICT_ERROR,
        "OperationInProgress" => git::OP_REASON_OPERATION_IN_PROGRESS_ERROR,
        "RemoteRefMissing" => git::OP_REASON_REMOTE_REF_MISSING_ERROR,
        "HookRejected" => git::OP_REASON_HOOK_REJECTED_ERROR,
        "LeaseViolation" => git::OP_REASON_LEASE_VIOLATION_ERROR,
        "RemoteRefUpdated" => git::OP_REASON_REMOTE_REF_UPDATED_ERROR,
        "NetworkFailed" => git::OP_REASON_NETWORK_FAILED_ERROR,
        "RemoteNotFound" => git::OP_REASON_REMOTE_NOT_FOUND_ERROR,
        "ProtectedBranch" => git::OP_REASON_PROTECTED_BRANCH_ERROR,
        "Cancelled" => git::OP_REASON_CANCELLED_ERROR,
        "StashConflict" => git::OP_REASON_STASH_CONFLICT_ERROR,
        "StashIndexConflict" => git::OP_REASON_STASH_INDEX_CONFLICT_ERROR,
        "StashUntrackedCollision" => git::OP_REASON_STASH_UNTRACKED_COLLISION_ERROR,
        "ConfirmationRequired" => git::OP_REASON_CONFIRMATION_REQUIRED_ERROR,
        "WorktreeLocked" => git::OP_REASON_WORKTREE_LOCKED_ERROR,
        "BranchChanged" => git::OP_REASON_BRANCH_CHANGED_ERROR,
        _ => git::OP_REASON_UNKNOWN_ERROR,
    }
}

fn retry_hint(kind: &str) -> Message {
    match kind {
        "NonFastForward" => git::FAILURE_NON_FAST_FORWARD_HINT,
        "AuthFailed" => git::FAILURE_AUTH_FAILED_HINT,
        "NetworkFailed" => git::FAILURE_NETWORK_FAILED_HINT,
        "DirtyWorktree" | "UntrackedWouldBeOverwritten" => git::FAILURE_DIRTY_WORKTREE_HINT,
        "LockHeld" => git::FAILURE_LOCK_HELD_HINT,
        "HookRejected" => git::FAILURE_HOOK_REJECTED_HINT,
        "ProtectedBranch" => git::FAILURE_PROTECTED_BRANCH_HINT,
        "RemoteNotFound" => git::FAILURE_REMOTE_NOT_FOUND_HINT,
        _ => common::ACTION_RETRY_LABEL,
    }
}

const MAX_DETAIL: usize = 200;

/// The first line with text, cut to a readable length.
pub fn first_line(text: &str) -> Option<String> {
    let line = text
        .split('\n')
        .map(str::trim)
        .find(|line| !line.is_empty())?;
    Some(match line.char_indices().nth(MAX_DETAIL) {
        Some((at, _)) => format!("{}…", &line[..at]),
        None => line.to_owned(),
    })
}

pub fn say(cx: &App, message: Message) -> String {
    t(cx, message, &[])
}

/// The failure's title and, for a hook's or an unknown error, its own words.
pub fn failure_parts(
    cx: &App,
    action: OpAction,
    error: Option<&OpFailure>,
) -> (String, Option<String>) {
    let what = say(cx, action.failed_title());
    let Some(error) = error else {
        return (what, None);
    };
    let title = join_sentences(&[&what, &say(cx, reason(&error.kind))]);
    let detail = match error.kind.as_str() {
        "HookRejected" => error.remote_message.as_deref(),
        "Unknown" => Some(error.message.as_str()),
        _ => None,
    };
    (title, detail.and_then(first_line))
}

pub fn failure_announcement(cx: &App, action: OpAction, error: Option<&OpFailure>) -> String {
    match failure_parts(cx, action, error) {
        (title, Some(detail)) => format!("{title} {detail}"),
        (title, None) => title,
    }
}

pub fn failure_notice(
    cx: &App,
    action: OpAction,
    error: Option<&OpFailure>,
    logged: bool,
) -> FailureNotice {
    let (title, detail) = failure_parts(cx, action, error);
    FailureNotice {
        title,
        detail,
        hint: error.map_or(common::ACTION_RETRY_LABEL, |e| retry_hint(&e.kind)),
        logged,
    }
}

pub fn auto_fetch_stopped(cx: &App, kind: &str) -> String {
    let why = say(cx, reason(kind));
    let stopped = t(
        cx,
        git::OP_AUTO_FETCH_STOPPED_ERROR,
        &[("reason", Arg::Text(why))],
    );
    join_sentences(&[&stopped, &say(cx, git::OP_AUTO_FETCH_RESUME_HINT)])
}

/// A sha shortened; any other target as it is.
pub fn short_target(target: &str) -> &str {
    let sha = (20..=40).contains(&target.len()) && target.bytes().all(|b| b.is_ascii_hexdigit());
    if sha { short_sha(target) } else { target }
}

/// A stash's own words, without git's `WIP on branch:` lead.
pub fn stash_label(entry: &StashEntry) -> &str {
    ["WIP on ", "On "]
        .iter()
        .find_map(|prefix| entry.message.strip_prefix(prefix)?.split_once(": "))
        .map_or(entry.message.as_str(), |(_, label)| label)
}

/// Whether the app stashed it for a checkout, by the backend's `AutoStashMessagePrefix`.
pub fn is_auto_stash(entry: &StashEntry) -> bool {
    stash_label(entry).starts_with("auto-stash: ")
}

/// The branch a stash came from, when it is not the current one.
pub fn origin_label<'a>(entry: &'a StashEntry, current: Option<&str>) -> Option<&'a str> {
    entry
        .branch
        .as_deref()
        .filter(|branch| Some(*branch) != current)
}

pub fn stash_ref(index: i64) -> String {
    format!("stash@{{{index}}}")
}

/// Once history is out, "0 remaining" would read as if nothing happened.
pub fn load_more_announcement(cx: &App, added: i64, remaining: i64, exhausted: bool) -> String {
    let locale = Clock::locale(cx);
    let (locale_added, locale_remaining) = (
        format::count(locale, added),
        format::count(locale, remaining),
    );
    if exhausted {
        t(
            cx,
            git::ANNOUNCE_LOAD_MORE_DONE_ANNOUNCE,
            &[("added", Arg::Text(locale_added))],
        )
    } else {
        t(
            cx,
            git::ANNOUNCE_LOAD_MORE_ANNOUNCE,
            &[
                ("added", Arg::Text(locale_added)),
                ("remaining", Arg::Text(locale_remaining)),
            ],
        )
    }
}

/// A keyboard user cannot see the spinner stop.
pub fn refresh_announcement(cx: &App, total_loaded: i64) -> String {
    t(
        cx,
        git::ANNOUNCE_REFRESHED_ANNOUNCE,
        &[("count", Arg::Count(total_loaded))],
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RevealNotice {
    /// Paging takes seconds and must not read as a hang.
    Loading,
    NotFound,
}

pub fn reveal_announcement(cx: &App, notice: RevealNotice) -> String {
    say(
        cx,
        match notice {
            RevealNotice::Loading => git::ANNOUNCE_REVEAL_LOADING_ANNOUNCE,
            RevealNotice::NotFound => git::ANNOUNCE_REVEAL_NOT_FOUND_ANNOUNCE,
        },
    )
}

/// What a fire-and-forget call of the graph view was doing when it failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AsyncFailure {
    ReloadGraph,
    ScrollToSelected,
    RevealSelected,
    LoadMoreHistory,
    Refresh,
    RevealCommit,
    /// Both texts take `changeRequestNoun`.
    OpenChangeRequest,
}

impl AsyncFailure {
    pub fn title(self) -> Message {
        match self {
            Self::ReloadGraph => git::ASYNC_RELOAD_GRAPH_TITLE,
            Self::ScrollToSelected => git::ASYNC_SCROLL_TO_SELECTED_TITLE,
            Self::RevealSelected => git::ASYNC_REVEAL_SELECTED_TITLE,
            Self::LoadMoreHistory => git::ASYNC_LOAD_MORE_HISTORY_TITLE,
            Self::Refresh => git::ASYNC_REFRESH_TITLE,
            Self::RevealCommit => git::ASYNC_REVEAL_COMMIT_TITLE,
            Self::OpenChangeRequest => git::ASYNC_OPEN_CHANGE_REQUEST_TITLE,
        }
    }

    /// The notice it leaves, with `error` as its detail and Retry as its hint.
    pub fn notice(self, cx: &App, error: String) -> FailureNotice {
        FailureNotice {
            title: say(cx, self.title()),
            detail: Some(error),
            hint: common::ACTION_RETRY_LABEL,
            logged: false,
        }
    }

    pub fn error(self) -> Message {
        match self {
            Self::ReloadGraph => git::ASYNC_RELOAD_GRAPH_ERROR,
            Self::ScrollToSelected => git::ASYNC_SCROLL_TO_SELECTED_ERROR,
            Self::RevealSelected => git::ASYNC_REVEAL_SELECTED_ERROR,
            Self::LoadMoreHistory => git::ASYNC_LOAD_MORE_HISTORY_ERROR,
            Self::Refresh => git::ASYNC_REFRESH_ERROR,
            Self::RevealCommit => git::ASYNC_REVEAL_COMMIT_ERROR,
            Self::OpenChangeRequest => git::ASYNC_OPEN_CHANGE_REQUEST_ERROR,
        }
    }
}
