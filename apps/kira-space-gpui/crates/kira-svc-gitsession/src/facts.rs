//! Git facts for the areas that reason about branches. They never build a git command line
//! themselves.

use std::collections::HashMap;
use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::OsStrExt as _;
use std::path::Path;

use kira_files::Service;
use kira_git_porcelain::branch_list::{BranchListRow, branch_list_args, parse_branch_list};
use kira_git_porcelain::containment::{
    cherry_args, log_patch_args, merged_refs_args, parse_cherry, parse_patch_ids, patch_id_args,
    three_dot_diff_args,
};
use kira_git_porcelain::diff_tree::{NumstatEntry, parse_numstat_records, range_numstat_args};
use kira_git_porcelain::inventory::{
    InventoryRef, inventory_args, parse_inventory, parse_snapshot, snapshot_args,
};
use kira_git_porcelain::left_right::parse_left_right_count;
use kira_git_porcelain::merge_tree::{MergePrediction, merge_tree_args, parse_merge_tree_output};
use kira_git_porcelain::ops::{
    ahead_behind_args, check_ref_format_branch_args, head_ref_args, remotes_args,
};
use kira_git_porcelain::reflog::{created_from_args, parse_created_from};
use kira_git_porcelain::worktree::WorktreeRecord;
use kira_svc_gitclient::{Call, Input, Spec, checked};
use kira_wire::codes;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

use crate::checks::valid_arg;
use crate::entry::RepoEntry;
use crate::error::GitError;
use crate::git::{line, records, unreadable, words};
use crate::worktree_state::git_dir_of;

const BASE_CANDIDATES: [&str; 2] = ["main", "master"];

/// The branch a rebase in the worktree at `path` detached from. It blocks.
fn rebasing_ref(path: &Path) -> Option<String> {
    let git_dir = git_dir_of(path)?;
    ["rebase-merge", "rebase-apply"]
        .into_iter()
        .find_map(|dir| {
            let file = git_dir.join(dir).join("head-name");
            let (raw, _) = Service::host().read(&file, 0).ok()?;
            Some(line(&raw)).filter(|name| !name.is_empty())
        })
}

impl RepoEntry {
    /// A rebase detaches, so `for-each-ref` misses which worktree holds the branch.
    async fn fill_rebasing(
        &self,
        call: &Call,
        records: &[WorktreeRecord],
        refs: &mut [InventoryRef],
    ) -> Result<(), GitError> {
        let detached: Vec<_> = records
            .iter()
            .filter(|record| record.detached)
            .map(|record| record.path.clone())
            .collect();
        let found = call.ctx.blocking(move || {
            let paths = detached.into_iter();
            paths
                .filter_map(|path| {
                    let name = rebasing_ref(Path::new(OsStr::from_bytes(&path)))?;
                    Some((name, path))
                })
                .collect::<HashMap<_, _>>()
        });
        let found = found.await?;
        for row in refs {
            if let Some(path) = found.get(&row.refname)
                && row.worktree_path.is_empty()
            {
                row.worktree_path = path.clone();
            }
        }
        Ok(())
    }

    /// Every local and remote-tracking branch, newest first.
    pub async fn branch_inventory(&self, call: &Call) -> Result<Vec<InventoryRef>, GitError> {
        let raw = self.read_one(call, inventory_args()).await?;
        let mut refs = parse_inventory(&raw).map_err(unreadable)?;
        let records = self.worktree_records(call).await?;
        self.fill_rebasing(call, &records, &mut refs).await?;
        Ok(refs)
    }

    /// The lean rows and the worktrees, one run each. Never cached.
    pub async fn ref_snapshot(
        &self,
        call: &Call,
    ) -> Result<(Vec<InventoryRef>, Vec<WorktreeRecord>), GitError> {
        let records = self.worktree_records(call).await?;
        let raw = self.read_one(call, snapshot_args()).await?;
        let mut refs = parse_snapshot(&raw).map_err(unreadable)?;
        self.fill_rebasing(call, &records, &mut refs).await?;
        Ok((refs, records))
    }

    /// The branch list, from one run, kept until the refs change.
    pub async fn branch_list(&self, call: &Call) -> Result<Vec<BranchListRow>, GitError> {
        let generation = self.generation();
        if let Some(rows) = self.caches.branch_list.get(generation) {
            return Ok(rows);
        }
        let raw = self.read_one(call, branch_list_args()).await?;
        let rows = parse_branch_list(&raw).map_err(unreadable)?;
        self.caches.branch_list.set(generation, rows.clone());
        Ok(rows)
    }

    /// What git noted when it made the branch; `None` without a reflog.
    pub async fn branch_created_from(&self, call: &Call, branch: &str) -> Option<String> {
        let args = created_from_args(branch);
        let output = self
            .read_allowing(call, self.dir(), args, &[0, 128])
            .await
            .ok()?;
        match output.code {
            0 => parse_created_from(&output.stdout),
            _ => None,
        }
    }

    /// `origin`, else the only remote.
    pub async fn default_remote(&self, call: &Call) -> Option<String> {
        let list = self
            .meta_value("remotes", async {
                Ok(self.remotes(call).await?.join("\n"))
            })
            .await
            .ok()?;
        let remotes: Vec<&str> = list.lines().collect();
        match remotes[..] {
            _ if remotes.contains(&"origin") => Some("origin".to_owned()),
            [only] => Some(only.to_owned()),
            _ => None,
        }
    }

    pub async fn remotes(&self, call: &Call) -> Result<Vec<String>, GitError> {
        let raw = self.read_one(call, remotes_args()).await?;
        let text = String::from_utf8_lossy(&raw);
        Ok(text.split_whitespace().map(str::to_owned).collect())
    }

    /// The names that may be the main branch when `origin/HEAD` names none, most likely first.
    pub fn review_base_candidates(&self) -> Vec<String> {
        let configured = self.wiring.settings.repo(self.dir()).review_base_candidates;
        if configured.is_empty() {
            BASE_CANDIDATES.map(str::to_owned).to_vec()
        } else {
            configured
        }
    }

    /// The first of `short_names` that `find` knows.
    async fn main_ref_of<T>(
        &self,
        call: &Call,
        find: impl Fn(&str) -> Option<T>,
    ) -> Result<Option<T>, GitError> {
        let origin_head = self.origin_head(call).await?;
        if !origin_head.is_empty()
            && let Some(found) = find(&origin_head)
        {
            return Ok(Some(found));
        }
        let candidates = self.review_base_candidates();
        let remote = self.default_remote(call).await;
        Ok(candidates.iter().find_map(|name| {
            let tracked = remote.as_ref().map(|remote| format!("{remote}/{name}"));
            tracked
                .and_then(|tracked| find(&tracked))
                .or_else(|| find(name))
        }))
    }

    /// The main branch and its commit: what `origin/HEAD` names, else the first candidate that
    /// exists.
    pub async fn main_ref(&self, call: &Call) -> Result<Option<(String, String)>, GitError> {
        let refs = self.refs(call).await?;
        self.main_ref_of(call, |name| {
            let row = crate::base::find_branch_ref(&refs, name)?;
            Some((row.refname.clone(), row.object_id.clone()))
        })
        .await
    }

    /// [`RepoEntry::main_ref`] over an inventory the caller already read.
    pub async fn main_ref_in(
        &self,
        call: &Call,
        inventory: &[InventoryRef],
    ) -> Result<Option<(String, String)>, GitError> {
        self.main_ref_of(call, |name| {
            let local = inventory
                .iter()
                .find(|row| row.remote.is_empty() && row.short == name);
            let found = local.or_else(|| {
                inventory.iter().find(|row| {
                    !row.remote.is_empty() && format!("{}/{}", row.remote, row.short) == name
                })
            })?;
            Some((found.refname.clone(), found.tip.clone()))
        })
        .await
    }

    /// [`RepoEntry::main_ref`] over the branch list, which has no commits.
    pub async fn main_ref_from_list(
        &self,
        call: &Call,
        rows: &[BranchListRow],
    ) -> Result<Option<String>, GitError> {
        self.main_ref_of(call, |name| {
            let local = rows
                .iter()
                .find(|row| row.remote.is_empty() && row.short == name);
            let found = local.or_else(|| {
                rows.iter().find(|row| {
                    !row.remote.is_empty() && format!("{}/{}", row.remote, row.short) == name
                })
            })?;
            Some(found.refname.clone())
        })
        .await
    }

    /// Commits only on `left`, and only on `right`.
    pub async fn ahead_behind(
        &self,
        call: &Call,
        left: &str,
        right: &str,
    ) -> Result<(i64, i64), GitError> {
        valid_arg("left", left)?;
        valid_arg("right", right)?;
        let raw = self.read_one(call, ahead_behind_args(left, right)).await?;
        parse_left_right_count(&raw).map_err(unreadable)
    }

    /// Line counts per file since `tip` left `base`, from their merge base.
    pub async fn range_changes(
        &self,
        call: &Call,
        base: &str,
        tip: &str,
    ) -> Result<Vec<NumstatEntry>, GitError> {
        valid_arg("base", base)?;
        valid_arg("tip", tip)?;
        let from = self.merge_base(call, base, tip).await?;
        let args = range_numstat_args(Some(from.as_deref().unwrap_or(base)), tip);
        let records = records(&self.read_one(call, args).await?)?;
        parse_numstat_records(&records).map_err(unreadable)
    }

    /// Which of `among` are ancestors of `tip`.
    pub async fn ancestors(
        &self,
        call: &Call,
        tip: &str,
        among: &[String],
    ) -> Result<Vec<String>, GitError> {
        valid_arg("tip", tip)?;
        for name in among {
            valid_arg("among", name)?;
        }
        if among.is_empty() {
            return Ok(Vec::new());
        }
        let args = merged_refs_args(tip, among);
        let raw = self.read_one(call, args).await?;
        let text = String::from_utf8_lossy(&raw);
        Ok(text.lines().map(str::to_owned).collect())
    }

    /// What a merge of the two would conflict on. Unrelated histories predict none.
    pub async fn merge_conflicts(
        &self,
        call: &Call,
        a: &str,
        b: &str,
    ) -> Result<MergePrediction, GitError> {
        valid_arg("a", a)?;
        valid_arg("b", b)?;
        let Some(base) = self.merge_base(call, a, b).await? else {
            return Ok(MergePrediction::Clean {
                tree_id: String::new(),
                messages: Vec::new(),
            });
        };
        let args = merge_tree_args(a, b, Some(&base));
        let output = self.read_allowing(call, self.dir(), args, &[0, 1]).await?;
        parse_merge_tree_output(&output.stdout, output.code).map_err(unreadable)
    }

    /// `git config --get`, empty when unset.
    pub async fn config_value(&self, call: &Call, key: &str) -> Result<String, GitError> {
        self.meta_value(&format!("config:{key}"), async {
            let args = words(&["config", "--get", key]);
            let output = self.read_allowing(call, self.dir(), args, &[0, 1]).await?;
            Ok(match output.code {
                0 => line(&output.stdout),
                _ => String::new(),
            })
        })
        .await
    }

    /// Commits of `head` with no equal patch upstream, and with one.
    pub async fn cherry(
        &self,
        call: &Call,
        upstream: &str,
        head: &str,
        limit: &str,
    ) -> Result<(usize, usize), GitError> {
        valid_arg("upstream", upstream)?;
        valid_arg("head", head)?;
        valid_arg("limit", limit)?;
        let raw = self
            .read_one(call, cherry_args(upstream, head, limit))
            .await?;
        Ok(parse_cherry(&raw))
    }

    /// The patch id of `base...tip`, `None` for an empty diff.
    pub async fn diff_patch_id(
        &self,
        call: &Call,
        base: &str,
        tip: &str,
    ) -> Result<Option<String>, GitError> {
        valid_arg("base", base)?;
        valid_arg("tip", tip)?;
        let ids = self.patch_ids(call, three_dot_diff_args(base, tip)).await?;
        Ok(ids.into_iter().next())
    }

    /// The patch ids of the last `count` commits of `rev`.
    pub async fn recent_patch_ids(
        &self,
        call: &Call,
        rev: &str,
        count: usize,
    ) -> Result<Vec<String>, GitError> {
        valid_arg("rev", rev)?;
        self.patch_ids(call, log_patch_args(rev, count)).await
    }

    /// Streams the patches of `producer` into `git patch-id`, under one read permit.
    async fn patch_ids(
        &self,
        call: &Call,
        producer: Vec<OsString>,
    ) -> Result<Vec<String>, GitError> {
        let _permit = self.read_permit(call).await?;
        let (runner, git) = (self.repo.runner(), self.repo.git());
        let spec = |args: &[OsString]| Spec {
            dir: Some(self.dir().clone()),
            args: args.to_vec(),
            read_only: true,
            ..Spec::default()
        };
        let sink_args = patch_id_args();
        let mut source = runner
            .start(call, &git, spec(&producer), Input::Closed)
            .await?;
        let mut sink = runner
            .start(call, &git, spec(&sink_args), Input::Piped)
            .await?;
        let pipes = (source.take_stdout(), sink.take_stdin(), sink.take_stdout());
        let (Some(mut patches), Some(mut input), Some(mut output)) = pipes else {
            return Err(GitError::new(
                codes::INTERNAL,
                "gitsession: a started git has no pipe",
            ));
        };
        let feed = async move {
            // A sink that ends early closes its input; its exit says why.
            tokio::io::copy(&mut patches, &mut input).await.ok();
            input.shutdown().await.ok();
        };
        let mut ids = Vec::new();
        let ((), read) = tokio::join!(feed, output.read_to_end(&mut ids));
        read.map_err(|error| GitError::new(codes::GIT_UNKNOWN, error.to_string()))?;
        let done = sink.wait().await;
        checked(call, &sink_args, done)?;
        let done = source.wait().await;
        checked(call, &producer, done)?;
        Ok(parse_patch_ids(&ids))
    }

    /// The full id of `sha`, `None` when this clone lacks it.
    pub async fn resolve_commit(&self, call: &Call, sha: &str) -> Result<Option<String>, GitError> {
        valid_arg("sha", sha)?;
        let commit = format!("{sha}^{{commit}}");
        let args = words(&["rev-parse", "--verify", "--quiet", &commit]);
        let output = self.read_allowing(call, self.dir(), args, &[0, 1]).await?;
        Ok((output.code == 0).then(|| line(&output.stdout)))
    }

    pub async fn check_branch_name(&self, call: &Call, name: &str) -> Result<bool, GitError> {
        if name.is_empty() || name.starts_with('-') {
            return Ok(false);
        }
        let args = check_ref_format_branch_args(name);
        let output = self
            .read_allowing(call, self.dir(), args, &[0, 128])
            .await?;
        Ok(output.code == 0)
    }

    /// The ref the HEAD of the worktree at `dir` points to.
    pub async fn worktree_head_ref(&self, call: &Call, dir: &Path) -> Result<String, GitError> {
        Ok(line(&self.read_in(call, dir, head_ref_args()).await?))
    }
}
