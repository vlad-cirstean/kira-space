//! One worktree of the repository, read and moved by its path.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use kira_files::Service;
use kira_git_porcelain::ops::{
    detach_head_args, fast_forward_ref_args, merge_ff_only_args, switch_args, switch_track_args,
};
use kira_git_porcelain::status::StatusResult;
use kira_svc_gitclient::Call;
use kira_wire::codes;
use kira_wire::gitpreflight::InProgressOperation;

use crate::checks::valid_arg;
use crate::entry::RepoEntry;
use crate::error::GitError;
use crate::git::{line, words};
use crate::preflight::{classify_in_progress, unmerged_paths};
use crate::state_files::read_state_files;

/// A worktree's git folder from its `.git` entry, without a run. It blocks.
pub(crate) fn git_dir_of(path: &Path) -> Option<PathBuf> {
    let files = Service::host();
    let dot = path.join(".git");
    if files.stat(&dot).ok()?.is_dir() {
        return Some(dot);
    }
    let (raw, _) = files.read(&dot, 0).ok()?;
    let text = String::from_utf8_lossy(&raw);
    let dir = text.trim().strip_prefix("gitdir:")?.trim();
    Some(path.join(dir))
}

impl RepoEntry {
    /// The half done operation in the worktree at `path`.
    pub async fn worktree_in_progress(
        &self,
        call: &Call,
        path: &Path,
        status: &StatusResult,
    ) -> Result<Option<InProgressOperation>, GitError> {
        let path = path.to_path_buf();
        let unmerged = unmerged_paths(status);
        let found = call.ctx.blocking(move || {
            let files = read_state_files(&git_dir_of(&path)?);
            classify_in_progress(&files, unmerged)
        });
        Ok(found.await?)
    }

    /// One write in `dir` under a write permit, in a task of its own.
    async fn write_in(
        self: &std::sync::Arc<Self>,
        call: &Call,
        dir: &Path,
        args: Vec<OsString>,
    ) -> Result<(), GitError> {
        let (entry, call, dir) = (self.clone(), call.clone(), dir.to_path_buf());
        self.own_task("git worktree write", async move {
            let _stale = entry.invalidate_on_drop();
            let _permit = entry.write_permit(&call).await?;
            let output = entry
                .spawn_git(&call, entry.write_spec(&dir, &args))
                .await?;
            if output.code == 0 {
                return Ok(());
            }
            let words: Vec<_> = args.iter().map(|arg| arg.to_string_lossy()).collect();
            let message = String::from_utf8_lossy(&output.stderr);
            Err(GitError::new(
                codes::GIT_UNKNOWN,
                format!("git {}: {}", words.join(" "), message.trim()),
            ))
        })
        .await
    }

    pub async fn fast_forward_worktree(
        self: &std::sync::Arc<Self>,
        call: &Call,
        dir: &Path,
        target: &str,
    ) -> Result<(), GitError> {
        valid_arg("target", target)?;
        self.write_in(call, dir, merge_ff_only_args(target)).await
    }

    /// Detaches at the same commit; files and local changes stay.
    pub async fn detach_worktree(
        self: &std::sync::Arc<Self>,
        call: &Call,
        dir: &Path,
    ) -> Result<(), GitError> {
        self.write_in(call, dir, detach_head_args()).await
    }

    pub async fn switch_worktree(
        self: &std::sync::Arc<Self>,
        call: &Call,
        dir: &Path,
        branch: &str,
    ) -> Result<(), GitError> {
        valid_arg("branch", branch)?;
        self.write_in(call, dir, switch_args(branch, false)).await
    }

    /// Makes `branch` from `remote_ref` at `dir`, tracking it.
    pub async fn switch_worktree_tracking(
        self: &std::sync::Arc<Self>,
        call: &Call,
        dir: &Path,
        branch: &str,
        remote_ref: &str,
    ) -> Result<(), GitError> {
        valid_arg("branch", branch)?;
        valid_arg("remote_ref", remote_ref)?;
        self.write_in(call, dir, switch_track_args(branch, remote_ref))
            .await
    }

    /// Moves a branch that is not checked out; fails once `reference` left `old`.
    pub async fn fast_forward_ref(
        self: &std::sync::Arc<Self>,
        call: &Call,
        reference: &str,
        new: &str,
        old: &str,
    ) -> Result<(), GitError> {
        valid_arg("reference", reference)?;
        valid_arg("new", new)?;
        valid_arg("old", old)?;
        let dir = self.dir().clone();
        self.write_in(call, &dir, fast_forward_ref_args(reference, new, old))
            .await
    }

    async fn head_query(
        &self,
        call: &Call,
        path: &Path,
        args: &[&str],
        ok: &[i32],
    ) -> Result<String, GitError> {
        let output = self.read_allowing(call, path, words(args), ok).await?;
        Ok(match output.code {
            0 => line(&output.stdout),
            _ => String::new(),
        })
    }

    /// The ref HEAD points to, empty when detached, and its commit.
    pub async fn worktree_head(
        &self,
        call: &Call,
        path: &Path,
    ) -> Result<(String, String), GitError> {
        let symbolic = ["symbolic-ref", "-q", "HEAD"];
        let reference = self.head_query(call, path, &symbolic, &[0, 1]).await?;
        let verify = ["rev-parse", "--verify", "-q", "HEAD"];
        let tip = self.head_query(call, path, &verify, &[0, 1]).await?;
        Ok((reference, tip))
    }

    /// The upstream's commit of the worktree's branch, empty when there is none.
    pub async fn worktree_upstream_tip(
        &self,
        call: &Call,
        path: &Path,
    ) -> Result<String, GitError> {
        let verify = ["rev-parse", "--verify", "-q", "@{upstream}"];
        self.head_query(call, path, &verify, &[0, 1, 128]).await
    }
}
