use std::path::Path;

use kira_git_porcelain::path::wire_text;
use kira_git_porcelain::status::{EntryKind, StatusEntry};
use kira_git_porcelain::working_diff::{
    empty_tree_hash_args, parse_empty_tree_hash, working_name_status_args,
};
use kira_svc_gitclient::Call;
use kira_wire::porcelain::{FileChange, FileChangeKind};

use crate::entry::RepoEntry;
use crate::error::GitError;

/// `git diff` never lists an untracked file.
fn add_untracked(changes: &mut Vec<FileChange>, entries: &[StatusEntry]) {
    let untracked = entries
        .iter()
        .filter(|entry| entry.kind == EntryKind::Untracked);
    changes.extend(untracked.map(|entry| FileChange {
        kind: FileChangeKind::ADDED,
        path: wire_text(&entry.path),
        ..FileChange::default()
    }));
}

impl RepoEntry {
    /// The empty tree, asked of git: its id differs with the object format.
    async fn empty_tree(&self, call: &Call) -> Result<String, GitError> {
        let raw = self.read_one(call, empty_tree_hash_args()).await?;
        Ok(parse_empty_tree_hash(&raw))
    }

    /// `working.detail`: the uncommitted files. Never cached.
    pub async fn working_detail(&self, call: &Call) -> Result<Vec<FileChange>, GitError> {
        let (status, _) = self.status_and_in_progress(call).await?;
        let base = match status.branch.unborn {
            true => self.empty_tree(call).await?,
            false => "HEAD".to_owned(),
        };
        let args = working_name_status_args(&base);
        let mut changes = self.file_changes(call, self.dir(), args).await?;
        add_untracked(&mut changes, &status.entries);
        Ok(changes)
    }

    /// The head of the worktree at `dir`, empty when unborn, and its uncommitted files.
    pub async fn worktree_changes(
        &self,
        call: &Call,
        dir: &Path,
    ) -> Result<(String, Vec<FileChange>), GitError> {
        let (_, head) = self.worktree_head(call, dir).await?;
        let base = match head.is_empty() {
            true => self.empty_tree(call).await?,
            false => head.clone(),
        };
        let args = working_name_status_args(&base);
        let mut changes = self.file_changes(call, dir, args).await?;
        let status = self.worktree_status(call, dir).await?;
        add_untracked(&mut changes, &status.entries);
        Ok((head, changes))
    }
}
