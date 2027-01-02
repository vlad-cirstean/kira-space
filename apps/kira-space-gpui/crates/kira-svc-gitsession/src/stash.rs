use std::collections::BTreeSet;

use kira_git_porcelain::diff_tree::{name_status_args, parse_name_status_records};
use kira_git_porcelain::path::wire_text;
use kira_git_porcelain::stash::{
    parse_stash_base_subjects, parse_stash_list, stash_base_subject_args, stash_list_args,
    stash_untracked_ls_tree_args,
};
use kira_svc_gitclient::Call;
use kira_wire::codes;
use kira_wire::gitsession::StashShowResult;
use kira_wire::porcelain::{FileChange, FileChangeKind, StashEntry};

use crate::entry::RepoEntry;
use crate::error::GitError;
use crate::git::{records, unreadable};

impl RepoEntry {
    /// Never cached: stash writes and checks read it again to catch a moved stack.
    pub async fn stash_list(&self, call: &Call) -> Result<Vec<StashEntry>, GitError> {
        let raw = self.read_one(call, stash_list_args()).await?;
        let provisional = parse_stash_list(&raw, &Default::default()).map_err(unreadable)?;
        let bases: BTreeSet<&str> = provisional.iter().map(|e| e.base_sha.as_str()).collect();
        if bases.is_empty() {
            return Ok(provisional);
        }
        // `%gs` cannot name a parent's subject, so the bases are read in one more run.
        let bases: Vec<&str> = bases.into_iter().collect();
        let subjects = self.read_one(call, stash_base_subject_args(&bases)).await?;
        let subjects = parse_stash_base_subjects(&subjects).map_err(unreadable)?;
        parse_stash_list(&raw, &subjects).map_err(unreadable)
    }

    pub(crate) async fn stash_entry(&self, call: &Call, sha: &str) -> Result<StashEntry, GitError> {
        let mut entries = self.stash_list(call).await?.into_iter();
        entries.find(|entry| entry.sha == sha).ok_or_else(|| {
            GitError::new(
                codes::BAD_REQUEST,
                "gitsession: no stash entry matches this sha",
            )
        })
    }

    /// `stash.show`: the stash against its base, with its untracked files as added.
    pub async fn stash_show(&self, call: &Call, sha: &str) -> Result<StashShowResult, GitError> {
        let entry = self.stash_entry(call, sha).await?;
        let changes = async {
            let args = name_status_args(Some(&entry.base_sha), &entry.sha);
            let raw = records(&self.read_one(call, args).await?)?;
            parse_name_status_records(&raw).map_err(unreadable)
        };
        let untracked = async {
            let Some(sha) = &entry.untracked_sha else {
                return Ok(Vec::new());
            };
            records(
                &self
                    .read_one(call, stash_untracked_ls_tree_args(sha))
                    .await?,
            )
        };
        let (changes, untracked) = tokio::join!(changes, untracked);
        let mut changes: Vec<FileChange> = changes?.iter().map(|change| change.wire()).collect();
        changes.extend(untracked?.iter().map(|path| FileChange {
            kind: FileChangeKind::ADDED,
            path: wire_text(path),
            ..FileChange::default()
        }));
        Ok(StashShowResult {
            sha: sha.to_owned(),
            changes,
        })
    }
}
