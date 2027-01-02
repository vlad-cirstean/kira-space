//! What a push or a pull would do, read before it is asked for.

use kira_git_porcelain::ops::{ahead_behind_args, pull_config_args, remote_tip_args};
use kira_svc_gitclient::Call;
use kira_wire::codes;
use kira_wire::gitpreflight::{PullPreflight, PushPreflight};

use crate::entry::RepoEntry;
use crate::error::GitError;
use crate::git::{line, records};
use crate::preflight::{
    PullConfig, PullInput, PushInput, classify_pull, classify_push, dirty_paths,
    resolve_pull_strategy, resolve_rebase_merges,
};

fn ahead_behind(raw: &[u8]) -> Result<(i64, i64), GitError> {
    let text = line(raw);
    let mut counts = text.split_whitespace().map(str::parse::<i64>);
    match (counts.next(), counts.next(), counts.next()) {
        (Some(Ok(ahead)), Some(Ok(behind)), None) => Ok((ahead, behind)),
        _ => Err(GitError::new(
            codes::GIT_UNKNOWN,
            format!("gitsession: unreadable ahead/behind counts: {text:?}"),
        )),
    }
}

/// `--null` output: one record per key, its value after a newline.
fn pull_config(raw: &[u8], branch: &str) -> Result<PullConfig, GitError> {
    let branch_key = format!("branch.{branch}.rebase");
    let mut config = PullConfig::default();
    for record in records(raw)? {
        let record = String::from_utf8_lossy(&record);
        let Some((key, value)) = record.split_once('\n') else {
            continue;
        };
        let slot = match key {
            "pull.rebase" => &mut config.pull_rebase,
            "pull.ff" => &mut config.pull_ff,
            key if key == branch_key => &mut config.branch_rebase,
            _ => continue,
        };
        *slot = Some(value.to_owned());
    }
    Ok(config)
}

impl RepoEntry {
    /// The branch on `remote` that `branch` tracks, else its own name. Never a same-name guess
    /// over a configured upstream.
    pub(crate) async fn upstream_branch(
        &self,
        call: &Call,
        remote: &str,
        branch: &str,
    ) -> Result<String, GitError> {
        let refs = self.refs_snapshot(call).await?;
        let upstream = refs
            .branches
            .iter()
            .filter(|row| row.short_name == branch)
            .find_map(|row| row.upstream.as_deref()?.strip_prefix("refs/remotes/"))
            .and_then(|rest| rest.split_once('/'))
            .filter(|(on, _)| *on == remote);
        Ok(upstream.map_or(branch, |(_, name)| name).to_owned())
    }

    /// The commit of the tracking ref, `None` when it does not exist.
    pub(crate) async fn remote_tip(
        &self,
        call: &Call,
        remote: &str,
        branch: &str,
    ) -> Result<Option<String>, GitError> {
        let args = remote_tip_args(remote, branch);
        let found = self.read_allowing(call, self.dir(), args, &[0, 1]).await?;
        Ok((found.code == 0).then(|| line(&found.stdout)))
    }

    /// `remote.pushPreflight`.
    pub async fn push_preflight(
        &self,
        call: &Call,
        remote: &str,
        branch: &str,
    ) -> Result<PushPreflight, GitError> {
        let remote_branch = self.upstream_branch(call, remote, branch).await?;
        self.push_preflight_to(call, remote, branch, &remote_branch)
            .await
    }

    /// [`RepoEntry::push_preflight`] against a named branch of the remote.
    pub async fn push_preflight_to(
        &self,
        call: &Call,
        remote: &str,
        branch: &str,
        remote_branch: &str,
    ) -> Result<PushPreflight, GitError> {
        let protected = self.wiring.settings.app().protected_branches;
        let tip = self.remote_tip(call, remote, remote_branch).await?;
        let (mut upstream, mut ahead, mut behind) = (None, 0, 0);
        if tip.is_some() {
            let reference = format!("refs/remotes/{remote}/{remote_branch}");
            let args = ahead_behind_args(&format!("refs/heads/{branch}"), &reference);
            (ahead, behind) = ahead_behind(&self.read_one(call, args).await?)?;
            upstream = Some(reference);
        }
        Ok(classify_push(PushInput {
            // The remote's name of the branch is what is protected.
            branch: remote_branch.to_owned(),
            upstream,
            ahead,
            behind,
            remote_tip: tip,
            protected: &protected,
        }))
    }

    /// `remote.pullPreflight`.
    pub async fn pull_preflight(
        &self,
        call: &Call,
        branch: &str,
        strategy_setting: &str,
    ) -> Result<PullPreflight, GitError> {
        let args = pull_config_args(branch);
        let config = self.read_allowing(call, self.dir(), args, &[0, 1]).await?;
        let config = pull_config(&config.stdout, branch)?;
        let (strategy, source) = resolve_pull_strategy(None, strategy_setting, &config);
        let rebase_merges = resolve_rebase_merges(&strategy, &source, &config);
        let refs = self.refs_snapshot(call).await?;
        let row = refs.branches.iter().find(|row| row.short_name == branch);
        let count = |key: &str| {
            row.and_then(|row| row.track.get(key)?.as_i64())
                .unwrap_or(0)
        };
        let (status, _) = self.status_and_in_progress(call).await?;
        Ok(classify_pull(PullInput {
            strategy,
            source,
            rebase_merges,
            upstream: row.and_then(|row| row.upstream.clone()),
            ahead: count("ahead"),
            behind: count("behind"),
            dirty: !dirty_paths(&status).is_empty(),
        }))
    }
}
