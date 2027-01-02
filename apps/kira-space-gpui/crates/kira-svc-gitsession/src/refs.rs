use std::path::Path;

use kira_git_porcelain::refs::{heads_refs_args, parse_ref_rows, tag_refs_args};
use kira_svc_gitclient::Call;
use kira_wire::gitclient::HeadState;
use kira_wire::gitsession::RefsResult;
use kira_wire::porcelain::RefRow;

use crate::entry::RepoEntry;
use crate::error::GitError;
use crate::git::unreadable;

/// What a bare checkout target names.
pub(crate) struct Target {
    pub(crate) kind: &'static str,
    pub(crate) name: String,
    pub(crate) checked_out_in: Option<String>,
}

/// Branches, then tags, then remote branches, so a local branch wins; else a commit.
pub(crate) fn resolve_target(refs: &RefsResult, target: &str) -> Target {
    let named = |rows: &[RefRow]| rows.iter().position(|row| row.short_name == target);
    let found = [
        ("branch", &refs.branches),
        ("tag", &refs.tags),
        ("remoteBranch", &refs.remote_branches),
    ]
    .into_iter()
    .find_map(|(kind, rows)| named(rows).map(|at| (kind, &rows[at])));
    match found {
        Some((kind, row)) => Target {
            kind,
            name: row.short_name.clone(),
            checked_out_in: row.checked_out_in.clone().filter(|_| kind == "branch"),
        },
        None => Target {
            kind: "sha",
            name: target.to_owned(),
            checked_out_in: None,
        },
    }
}

/// This worktree's own branch is not "checked out elsewhere".
fn subtract_own(rows: &mut [RefRow], root: Option<&Path>) {
    for row in rows {
        let own = row.checked_out_in.as_deref().map(Path::new);
        // `Path` compares by component, so a trailing slash does not matter.
        if own.is_some() && own == root {
            row.checked_out_in = None;
        }
    }
}

impl RepoEntry {
    /// `refs.list`, cached until the refs change.
    pub async fn refs(&self, call: &Call) -> Result<RefsResult, GitError> {
        let generation = self.generation();
        if let Some(cached) = self.caches.refs.get(generation, self.now()) {
            return Ok(cached);
        }
        let refs = self.refs_snapshot(call).await?;
        self.caches.refs.set(generation, self.now(), refs.clone());
        Ok(refs)
    }

    /// Read anew: a check before a write must not see refs from before a prune.
    pub(crate) async fn refs_snapshot(&self, call: &Call) -> Result<RefsResult, GitError> {
        let generation = self.generation();
        let heads = self.read_one(call, heads_refs_args()).await?;
        let heads = parse_ref_rows(&heads, false).map_err(unreadable)?;
        let tags = self.read_one(call, tag_refs_args()).await?;
        let mut refs = RefsResult {
            tags: parse_ref_rows(&tags, true).map_err(unreadable)?,
            ..RefsResult::default()
        };
        let mut on = None;
        for row in heads {
            match row.kind.as_str() {
                "branch" => {
                    if row.is_head {
                        on = Some(row.short_name.clone());
                    }
                    refs.branches.push(row);
                }
                "remoteBranch" => refs.remote_branches.push(row),
                _ => {}
            }
        }
        let root = self.repo.identity.root.as_deref();
        subtract_own(&mut refs.branches, root);
        subtract_own(&mut refs.remote_branches, root);
        // A detached or unborn HEAD is no ref, so it is resolved.
        refs.head = match on {
            Some(name) => {
                let head = HeadState {
                    kind: "branch".to_owned(),
                    name,
                    sha: String::new(),
                };
                self.set_head(generation, &head);
                head
            }
            None => self.head(call).await?,
        };
        Ok(refs)
    }
}
