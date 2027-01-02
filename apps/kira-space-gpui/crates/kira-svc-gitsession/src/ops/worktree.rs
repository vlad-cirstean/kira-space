//! Adding and removing a worktree, each checked again right before the write.

use std::ffi::OsStr;
use std::path::PathBuf;

use kira_files::{RenameOptions, Service, WriteOptions};
use kira_git_porcelain::ops::{
    worktree_add_detach_args, worktree_add_existing_branch_args, worktree_add_new_branch_args,
    worktree_remove_args,
};
use kira_svc_gitclient::Call;
use kira_wire::gitpreflight::{WorktreeAddPreflight, WorktreeRemovePreflight};
use kira_wire::gitsession::{OpError, OpRequest};

use super::{Prepared, refusal};
use crate::entry::RepoEntry;
use crate::error::GitError;
use crate::git::words;
use crate::worktree::{NewWorktree, dirty_token, find, record_path};

/// Left in a folder that could not move back; the trash sweep skips a folder holding it.
pub const TRASH_KEEP_MARKER: &str = ".kira-keep";

const CHANGED: &str = "The uncommitted changes in this worktree changed since you reviewed them. \
                       Review them again before discarding.";

fn add_blocked(preflight: &WorktreeAddPreflight) -> OpError {
    let Some(first) = preflight.blockers.first() else {
        return refusal("Unknown", "This worktree cannot be created.");
    };
    match first.kind.as_str() {
        "pathExists" => refusal("AlreadyExists", format!("{} already exists.", first.path)),
        "branchExists" => refusal(
            "AlreadyExists",
            format!("A branch named {:?} already exists.", first.branch),
        ),
        "branchCheckedOutElsewhere" => refusal(
            "WorktreeConflict",
            format!(
                "{:?} is already checked out at {}.",
                first.branch, first.worktree_path
            ),
        ),
        "unknownStartPoint" => refusal(
            "NotFound",
            format!("{} does not resolve to a commit.", first.start_point),
        ),
        _ => refusal("Unknown", "The worktree path is invalid."),
    }
}

/// Why a check blocks a removal, in words.
pub fn remove_blocked(preflight: &WorktreeRemovePreflight) -> OpError {
    let Some(first) = preflight.blockers.first() else {
        return refusal("Unknown", "This worktree cannot be removed.");
    };
    let text = match first.kind.as_str() {
        "locked" => {
            return refusal(
                "WorktreeLocked",
                format!(
                    "This worktree is locked ({}) — unlock it first.",
                    first.reason
                ),
            );
        }
        "mainWorktree" => "The main worktree cannot be removed.",
        "currentWorktree" => "This worktree is open in this window and cannot remove itself.",
        "openInAnotherWindow" => "This worktree is open in another window — close it there first.",
        _ => "This path is not one of this repository's worktrees.",
    };
    refusal("Unknown", text)
}

pub(super) struct MoveAside {
    path: PathBuf,
    to: PathBuf,
    force: bool,
    token: Option<String>,
}

/// A worktree folder that was moved out of git's way.
pub(super) struct Moved {
    from: PathBuf,
    to: PathBuf,
}

const NO_REPLACE: RenameOptions = RenameOptions { no_replace: true };

impl Moved {
    pub(super) async fn undo(self, call: &Call) {
        // Detached: a cancelled call must still put the folder back.
        let moved = call.ctx.detached().blocking(move || {
            let files = Service::host();
            if let Err(error) = files.rename(&self.to, &self.from, NO_REPLACE) {
                tracing::error!(
                    scope = "git",
                    %error,
                    trash = %self.to.display(),
                    "worktree remove failed and the folder could not move back"
                );
                let marker = self.to.join(TRASH_KEEP_MARKER);
                if let Err(error) = files.write(&marker, b"", &WriteOptions::default()) {
                    tracing::error!(scope = "git", %error, "could not mark the kept folder");
                }
            }
        });
        if let Err(error) = moved.await {
            tracing::error!(scope = "git", error = %error.into_wire().message, "move back failed");
        }
    }
}

impl RepoEntry {
    pub(super) async fn prepare_worktree_add(
        &self,
        call: &Call,
        request: &OpRequest,
    ) -> Result<Prepared, GitError> {
        let new = NewWorktree {
            path: request.path.clone(),
            mode: request.mode.clone(),
            branch: request.branch.clone(),
            start_point: request.start_point.clone(),
        };
        let preflight = self.preflight_worktree_add(call, &new).await?;
        if preflight.verdict == "blocked" {
            return Ok(Prepared {
                refused: Some(add_blocked(&preflight)),
                ..Prepared::default()
            });
        }
        let path = OsStr::new(&new.path);
        Ok(Prepared::run(match new.mode.as_str() {
            "existingBranch" => worktree_add_existing_branch_args(path, &new.branch),
            "newBranch" => worktree_add_new_branch_args(path, &new.branch, &new.start_point),
            "detach" => worktree_add_detach_args(path, &new.start_point),
            mode => {
                return Ok(Prepared::refuse(
                    "Unknown",
                    format!("unrecognised worktree creation mode: {mode}"),
                ));
            }
        }))
    }

    pub(super) async fn prepare_worktree_remove(
        &self,
        call: &Call,
        request: &OpRequest,
        move_aside_to: Option<PathBuf>,
    ) -> Result<Prepared, GitError> {
        let preflight = self.preflight_worktree_remove(call, &request.path).await?;
        if preflight.verdict == "blocked" {
            return Ok(Prepared {
                refused: Some(remove_blocked(&preflight)),
                ..Prepared::default()
            });
        }
        let force = preflight.verdict == "dirty";
        if force {
            match &request.confirm_token {
                None => {
                    return Ok(Prepared::refuse(
                        "ConfirmationRequired",
                        "This worktree has uncommitted changes. Discard them to remove it.",
                    ));
                }
                Some(token) if *token != preflight.confirm_token => {
                    return Ok(Prepared::refuse("ConfirmationRequired", CHANGED));
                }
                Some(_) => {}
            }
        }
        // The wire's text is lossy for a path that is no UTF-8: git gets the listed bytes.
        let records = self.worktree_records(call).await?;
        let path =
            find(&records, &request.path).map_or_else(|| PathBuf::from(&request.path), record_path);
        let mut prepared = Prepared::run(worktree_remove_args(path.as_os_str(), force));
        prepared.move_aside = move_aside_to.map(|to| MoveAside {
            path,
            to,
            force,
            token: request.confirm_token.clone(),
        });
        Ok(prepared)
    }

    /// Repeats, under the write permit, the checks `git worktree remove` makes itself, as git
    /// never checks a folder that was moved away: lock, uncommitted changes, submodules. A change
    /// refuses a discard. Anything else leaves the folder where git's own checks decide.
    async fn still_removable(&self, call: &Call, plan: &MoveAside) -> Result<bool, OpError> {
        let Ok(records) = self.worktree_records_held(call).await else {
            return Ok(false);
        };
        let target = records
            .iter()
            .find(|record| record_path(record) == plan.path);
        if target.is_none_or(|target| target.locked) {
            return Ok(false);
        }
        let Ok(status) = self.status_held(call, &plan.path).await else {
            return Ok(false);
        };
        let token = dirty_token(&status);
        if plan.force {
            return match &plan.token {
                Some(seen) if *seen == token => Ok(true),
                _ => Err(refusal("ConfirmationRequired", CHANGED)),
            };
        }
        if !token.is_empty() {
            return Ok(false);
        }
        let staged = words(&["ls-files", "--stage"]);
        let Ok(listed) = self.query(call, &plan.path, staged, &[0]).await else {
            return Ok(false);
        };
        let submodule = listed
            .stdout
            .split(|&byte| byte == b'\n')
            .any(|line| line.starts_with(b"160000 "));
        Ok(!submodule)
    }

    /// A rename that fails, as across filesystems, leaves git to remove the folder in place.
    pub(super) async fn move_aside(
        &self,
        call: &Call,
        plan: &MoveAside,
    ) -> Result<Option<Moved>, OpError> {
        if !self.still_removable(call, plan).await? {
            return Ok(None);
        }
        let (from, to) = (plan.path.clone(), plan.to.clone());
        let renamed = call.ctx.detached().blocking(move || {
            let renamed = Service::host().rename(&from, &to, NO_REPLACE);
            match renamed {
                Ok(()) => Some(Moved { from, to }),
                Err(error) => {
                    tracing::debug!(scope = "git", %error, "move aside failed, removing in place");
                    None
                }
            }
        });
        Ok(renamed.await.unwrap_or_default())
    }
}
