use kira_git_porcelain::diff_tree::{
    name_status_args, parse_name_status_records, range_name_status_args,
};
use kira_git_porcelain::log::parse_log_record_from_raw;
use kira_git_porcelain::show::{
    parse_show_body_and_signature, show_body_and_signature_args, show_metadata_args,
};
use kira_svc_gitclient::Call;
use kira_wire::porcelain::{CommitDetail, FileChange};

use super::bad_request;
use crate::checks::valid_arg;
use crate::entry::RepoEntry;
use crate::error::GitError;
use crate::git::{records, unreadable};

/// The commit a diff of `parent_index` starts at; `None` for a root commit.
fn base_of(parents: &[String], parent_index: i64) -> Result<Option<&str>, GitError> {
    if parents.is_empty() && parent_index == 0 {
        return Ok(None);
    }
    let parent = usize::try_from(parent_index)
        .ok()
        .and_then(|at| parents.get(at));
    match parent {
        Some(parent) => Ok(Some(parent)),
        None => Err(bad_request("gitsession: parentIndex is out of range")),
    }
}

impl RepoEntry {
    /// The changed files that `diff-tree` or `diff` names.
    pub(super) async fn file_changes(
        &self,
        call: &Call,
        dir: &std::path::Path,
        args: Vec<std::ffi::OsString>,
    ) -> Result<Vec<FileChange>, GitError> {
        let records = records(&self.read_in(call, dir, args).await?)?;
        let changes = parse_name_status_records(&records).map_err(unreadable)?;
        Ok(changes.iter().map(|change| change.wire()).collect())
    }

    /// The files `to` changes from `from`, renames followed.
    pub async fn range_files(
        &self,
        call: &Call,
        from: &str,
        to: &str,
    ) -> Result<Vec<FileChange>, GitError> {
        valid_arg("from", from)?;
        valid_arg("to", to)?;
        let args = range_name_status_args(Some(from), to);
        self.file_changes(call, self.dir(), args).await
    }

    /// `commit.detail`, against the parent at `parent_index`.
    pub async fn commit_detail(
        &self,
        call: &Call,
        sha: &str,
        parent_index: i64,
    ) -> Result<CommitDetail, GitError> {
        valid_arg("sha", sha)?;
        let key = (sha.to_owned(), parent_index);
        let generation = self.generation();
        if let Some((read, detail)) = self.caches.detail.get(&key)
            && read == generation
        {
            return Ok(detail);
        }
        let raw = self.read_one(call, show_metadata_args(sha)).await?;
        let commit = parse_log_record_from_raw(&raw).map_err(unreadable)?;
        let from = base_of(&commit.parents, parent_index)?;
        let body = async {
            let raw = self
                .read_one(call, show_body_and_signature_args(sha))
                .await?;
            parse_show_body_and_signature(&raw).map_err(unreadable)
        };
        let files = self.file_changes(call, self.dir(), name_status_args(from, sha));
        let (body, files) = tokio::join!(body, files);
        let (signature, trailers, body) = body?;
        let detail = CommitDetail {
            sha: commit.sha,
            parents: commit.parents,
            author: commit.author,
            committer: commit.committer,
            subject: commit.subject,
            body,
            trailers,
            signature,
            decoration: commit.decoration,
            parent_index,
            files: files?,
        };
        self.caches.detail.set(key, (generation, detail.clone()), 1);
        Ok(detail)
    }
}
