//! The reads that a check needs; the decision is `preflight`'s.

use kira_git_porcelain::log::parse_log_record_from_raw;
use kira_git_porcelain::ops::rewritten_paths_args;
use kira_git_porcelain::path::wire_text;
use kira_git_porcelain::show::show_metadata_args;
use kira_svc_gitclient::Call;
use kira_wire::codes;
use kira_wire::gitpreflight::{CheckoutPreflight, CheckoutTarget, StashBranchPreflight};

use crate::entry::RepoEntry;
use crate::error::GitError;
use crate::git::{records, unreadable};
use crate::preflight::{
    CheckoutInput, StashBranchInput, classify_checkout, classify_stash_branch, dirty_paths,
};
use crate::refs::{Target, resolve_target};

/// Refuses a caller's remote or revision that git would read as a flag, as `--upload-pack=<cmd>`.
/// Every public way into git checks its own, so no handler has to.
pub(crate) fn valid_arg(field: &str, value: &str) -> Result<(), GitError> {
    if value.is_empty() || value.starts_with('-') {
        return Err(GitError::new(
            codes::BAD_REQUEST,
            format!("gitsession: argument must not be empty or begin with '-' ({field})"),
        ));
    }
    Ok(())
}

impl RepoEntry {
    /// The paths a checkout of `target` would rewrite.
    async fn rewritten_paths(&self, call: &Call, target: &str) -> Result<Vec<String>, GitError> {
        valid_arg("target", target)?;
        let raw = self.read_one(call, rewritten_paths_args(target)).await?;
        Ok(records(&raw)?.iter().map(|path| wire_text(path)).collect())
    }

    /// Whether `rev` names a commit.
    pub(crate) async fn resolves(&self, call: &Call, rev: &str) -> Result<bool, GitError> {
        if rev.is_empty() || rev.starts_with('-') {
            return Ok(false);
        }
        let args = show_metadata_args(rev);
        let output = self
            .read_allowing(call, self.dir(), args, &[0, 128])
            .await?;
        if output.code != 0 {
            return Ok(false);
        }
        parse_log_record_from_raw(&output.stdout).map_err(unreadable)?;
        Ok(true)
    }

    async fn classify_target(
        &self,
        call: &Call,
        target: Target,
        mode: &str,
    ) -> Result<CheckoutPreflight, GitError> {
        let (status, rewritten) = tokio::join!(
            self.status_and_in_progress(call),
            self.rewritten_paths(call, &target.name),
        );
        let (status, in_progress) = status?;
        Ok(classify_checkout(CheckoutInput {
            target: CheckoutTarget {
                kind: target.kind.to_owned(),
                name: target.name,
            },
            mode: mode.to_owned(),
            dirty: dirty_paths(&status),
            rewritten: rewritten?,
            in_progress,
            checked_out_in: target.checked_out_in,
            stash_available: true,
        }))
    }

    /// `preflight.checkout`.
    pub async fn preflight_checkout(
        &self,
        call: &Call,
        target: &str,
        mode: &str,
    ) -> Result<CheckoutPreflight, GitError> {
        let refs = self.refs_snapshot(call).await?;
        self.classify_target(call, resolve_target(&refs, target), mode)
            .await
    }

    /// `preflight.stashBranch`: the checkout of the stash's base, and the branch's name.
    pub async fn preflight_stash_branch(
        &self,
        call: &Call,
        sha: &str,
        branch: &str,
    ) -> Result<StashBranchPreflight, GitError> {
        let entry = self.stash_entry(call, sha).await?;
        let refs = self.refs_snapshot(call).await?;
        let base = Target {
            kind: "sha",
            name: entry.base_sha,
            checked_out_in: None,
        };
        Ok(classify_stash_branch(StashBranchInput {
            name: branch.to_owned(),
            exists: refs.branches.iter().any(|row| row.short_name == branch),
            checkout: self.classify_target(call, base, "switch").await?,
        }))
    }
}
