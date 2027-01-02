use std::path::Path;

use kira_git_porcelain::status::{StatusResult, parse_status, status_args};
use kira_svc_gitclient::Call;
use kira_wire::gitclient::HeadState;
use kira_wire::gitpreflight::{InProgressOperation, StatusSummary};

use crate::entry::RepoEntry;
use crate::error::GitError;
use crate::git::{records, unreadable};
use crate::preflight::{
    DIRTY_PATHS_DISPLAY_CAP, classify_in_progress, head_state, summarize_status, unmerged_paths,
};
use crate::state_files::read_state_files;

pub(crate) fn parsed(raw: &[u8]) -> Result<StatusResult, GitError> {
    parse_status(&records(raw)?).map_err(unreadable)
}

impl RepoEntry {
    /// One status run and the state files together, so every caller agrees on "in progress".
    pub(crate) async fn status_and_in_progress(
        &self,
        call: &Call,
    ) -> Result<(StatusResult, Option<InProgressOperation>), GitError> {
        let generation = self.generation();
        let status = async { parsed(&self.read_one(call, status_args()).await?) };
        let git_dir = self.repo.identity.git_dir.clone();
        let files = call.ctx.blocking(move || read_state_files(&git_dir));
        let (status, files) = tokio::join!(status, files);
        let status = status?;
        let files = files?;
        let in_progress = classify_in_progress(&files, unmerged_paths(&status));
        let head = head_state(&status.branch);
        self.set_head(
            generation,
            &HeadState {
                kind: head.kind,
                name: head.name,
                sha: head.sha,
            },
        );
        Ok((status, in_progress))
    }

    /// `status.get`: the shown paths are capped, the counts are whole.
    pub async fn status(&self, call: &Call) -> Result<StatusSummary, GitError> {
        let (status, in_progress) = self.status_and_in_progress(call).await?;
        let mut summary = summarize_status(&status, in_progress);
        summary.dirty_truncated = summary.dirty_paths.len() > DIRTY_PATHS_DISPLAY_CAP;
        summary.dirty_paths.truncate(DIRTY_PATHS_DISPLAY_CAP);
        summary.auto_fetch = self.auto_fetch_status();
        Ok(summary)
    }

    /// What a write left. The write happened, so a failed read is logged and no failure of it.
    pub(crate) async fn read_back(
        &self,
        call: &Call,
    ) -> (Option<StatusResult>, Option<InProgressOperation>, HeadState) {
        let (status, in_progress) = match self.status_and_in_progress(call).await {
            Ok((status, in_progress)) => (Some(status), in_progress),
            Err(error) => {
                tracing::warn!(scope = "gitsession", %error, "read-back after a write failed");
                (None, None)
            }
        };
        let head = match self.head(call).await {
            Ok(head) => head,
            Err(error) => {
                tracing::warn!(scope = "gitsession", %error, "head read-back after a write failed");
                self.last_head()
            }
        };
        (status, in_progress, head)
    }

    /// The status of the worktree at `path`, under a read permit.
    pub(crate) async fn worktree_status(
        &self,
        call: &Call,
        path: &Path,
    ) -> Result<StatusResult, GitError> {
        parsed(&self.read_in(call, path, status_args()).await?)
    }
}
