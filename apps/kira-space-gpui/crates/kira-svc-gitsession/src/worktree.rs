//! Worktrees: the list and the checks before one is added or removed.

use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::{OsStrExt as _, OsStringExt as _};
use std::path::{Path, PathBuf};

use kira_files::Service;
use kira_git_porcelain::path::wire_text;
use kira_git_porcelain::status::{EntryKind, StatusEntry, status_args};
use kira_git_porcelain::worktree::{WorktreeRecord, parse_worktree_list, worktree_list_args};
use kira_svc_gitclient::Call;
use kira_wire::gitpreflight::{WorktreeAddPreflight, WorktreeRemovePreflight};
use kira_wire::gitsession::{WorktreeEntry, WorktreeLockInfo, WorktreePrunableInfo};
use sha2::{Digest, Sha256};

use crate::entry::RepoEntry;
use crate::error::GitError;
use crate::preflight::{
    WorktreeAddInput, WorktreeRemoveInput, classify_worktree_add, classify_worktree_remove,
};
use crate::status::parsed;

/// What a worktree is to be made of.
#[derive(Clone, Debug, Default)]
pub struct NewWorktree {
    pub path: String,
    /// `existingBranch`, `newBranch` or `detach`.
    pub mode: String,
    pub branch: String,
    pub start_point: String,
}

pub(crate) fn record_path(record: &WorktreeRecord) -> PathBuf {
    PathBuf::from(OsStr::from_bytes(&record.path))
}

/// `path` with `.` and `..` resolved, by name alone.
pub(crate) fn cleaned(path: &Path) -> PathBuf {
    let bytes = kira_base::path::clean(path.as_os_str().as_bytes());
    PathBuf::from(OsString::from_vec(bytes))
}

/// The listed worktree at `path`, compared by cleaned components.
pub(crate) fn find<'a>(records: &'a [WorktreeRecord], path: &str) -> Option<&'a WorktreeRecord> {
    let wanted = cleaned(Path::new(path));
    records
        .iter()
        .find(|record| cleaned(Path::new(&wire_text(&record.path))) == wanted)
}

/// Whether `path` is `root` or lies in it, by name alone: a question of nesting, not a boundary.
fn inside(path: &str, root: &Path) -> bool {
    let (Ok(path), Ok(root)) = (std::path::absolute(path), std::path::absolute(root)) else {
        return false;
    };
    cleaned(&path).starts_with(cleaned(&root))
}

/// A fingerprint of the uncommitted set the user saw, empty when clean. Contents are not in it.
pub fn dirty_token(entries: &[StatusEntry]) -> String {
    let mut lines: Vec<Vec<u8>> = entries
        .iter()
        .filter_map(|entry| {
            let kind = match entry.kind {
                EntryKind::Ordinary => "ordinary",
                EntryKind::Renamed => "renamed",
                EntryKind::Unmerged => "unmerged",
                EntryKind::Untracked => "untracked",
                EntryKind::Ignored => return None,
            };
            let mut line = format!("{kind} ").into_bytes();
            line.extend([entry.staged, entry.unstaged, b' ']);
            line.extend_from_slice(&entry.path);
            line.extend_from_slice(b" <- ");
            line.extend_from_slice(&entry.original_path);
            Some(line)
        })
        .collect();
    if lines.is_empty() {
        return String::new();
    }
    lines.sort();
    let sum = Sha256::digest(lines.join(&b'\n'));
    kira_base::digest::hex(&sum[..16])
}

impl RepoEntry {
    pub(crate) async fn worktree_records(
        &self,
        call: &Call,
    ) -> Result<Vec<WorktreeRecord>, GitError> {
        let raw = self.read_one(call, worktree_list_args()).await?;
        Ok(parse_worktree_list(&raw))
    }

    /// Under the caller's write permit.
    pub(crate) async fn worktree_records_held(
        &self,
        call: &Call,
    ) -> Result<Vec<WorktreeRecord>, GitError> {
        let output = self
            .query(call, self.dir(), worktree_list_args(), &[0])
            .await?;
        Ok(parse_worktree_list(&output.stdout))
    }

    pub(crate) async fn status_held(
        &self,
        call: &Call,
        dir: &Path,
    ) -> Result<Vec<StatusEntry>, GitError> {
        let output = self.query(call, dir, status_args(), &[0]).await?;
        Ok(parsed(&output.stdout)?.entries)
    }

    /// `worktree.list`. The first record is the main worktree.
    pub async fn worktrees(&self, call: &Call) -> Result<Vec<WorktreeEntry>, GitError> {
        let records = self.worktree_records(call).await?;
        let root = self.repo.identity.root.clone().unwrap_or_default();
        Ok(records
            .iter()
            .enumerate()
            .map(|(index, record)| {
                let path = wire_text(&record.path);
                let current = record_path(record) == root;
                let text = |bytes: &[u8]| (!bytes.is_empty()).then(|| wire_text(bytes));
                WorktreeEntry {
                    head: text(record.head.as_ref()),
                    branch: text(record.branch.as_ref()),
                    is_bare: record.bare,
                    is_detached: record.detached,
                    is_main: index == 0,
                    is_current: current,
                    locked: record.locked.then(|| WorktreeLockInfo {
                        reason: wire_text(record.locked_reason.as_ref()),
                    }),
                    prunable: record.prunable.then(|| WorktreePrunableInfo {
                        reason: wire_text(record.prunable_reason.as_ref()),
                    }),
                    open_elsewhere: !current && self.is_open_elsewhere(&path),
                    path,
                }
            })
            .collect())
    }

    /// `preflight.worktreeAdd`.
    pub async fn preflight_worktree_add(
        &self,
        call: &Call,
        new: &NewWorktree,
    ) -> Result<WorktreeAddPreflight, GitError> {
        let refs = self.refs_snapshot(call).await?;
        let path = PathBuf::from(&new.path);
        let (exists, parent_missing) = call
            .ctx
            .blocking(move || {
                let files = Service::host();
                let exists = files.stat(&path).is_ok();
                let parent = path.parent().is_some_and(|dir| files.stat(dir).is_err());
                (exists, !exists && parent)
            })
            .await?;
        let existing = new.mode == "existingBranch";
        let branch = refs
            .branches
            .iter()
            .find(|row| row.short_name == new.branch);
        let mut checked_out_elsewhere = None;
        if existing {
            checked_out_elsewhere = branch.and_then(|row| row.checked_out_in.clone());
            // This worktree's own branch was taken out of the refs.
            if checked_out_elsewhere.is_none()
                && refs.head.kind == "branch"
                && refs.head.name == new.branch
            {
                let root = self.repo.identity.root.as_deref();
                checked_out_elsewhere = root.map(|root| root.to_string_lossy().into_owned());
            }
        }
        let start = if existing {
            &new.branch
        } else {
            &new.start_point
        };
        let identity = &self.repo.identity;
        let root = identity.root.clone().unwrap_or_default();
        let branch_exists = new.mode == "newBranch" && branch.is_some();
        Ok(classify_worktree_add(WorktreeAddInput {
            path: new.path.clone(),
            mode: new.mode.clone(),
            branch: new.branch.clone(),
            start_point: new.start_point.clone(),
            path_exists: exists,
            path_inside_repo: inside(&new.path, &root),
            path_inside_git_dir: [&root.join(".git"), &identity.git_dir, &identity.common_dir]
                .into_iter()
                .any(|dir| inside(&new.path, dir)),
            parent_missing,
            checked_out_elsewhere,
            branch_exists,
            start_point_resolves: self.resolves(call, start).await?,
        }))
    }

    /// `preflight.worktreeRemove`.
    pub async fn preflight_worktree_remove(
        &self,
        call: &Call,
        path: &str,
    ) -> Result<WorktreeRemovePreflight, GitError> {
        let records = self.worktree_records(call).await?;
        let mut input = WorktreeRemoveInput {
            path: path.to_owned(),
            ..WorktreeRemoveInput::default()
        };
        let Some(target) = find(&records, path) else {
            return Ok(classify_worktree_remove(input));
        };
        let target_path = record_path(target);
        input.is_worktree = true;
        input.is_main = records.first().is_some_and(|main| main.path == target.path);
        input.is_current = Some(target_path.as_path()) == self.repo.identity.root.as_deref();
        input.open_elsewhere = self.is_open_elsewhere(&wire_text(&target.path));
        input.locked_reason = target
            .locked
            .then(|| wire_text(target.locked_reason.as_ref()));
        if !(input.is_main
            || input.is_current
            || input.open_elsewhere
            || input.locked_reason.is_some())
        {
            let status = self.worktree_status(call, &target_path).await?;
            input.dirty_token = dirty_token(&status.entries);
        }
        Ok(classify_worktree_remove(input))
    }
}
