//! What other areas ask about two revisions and about blobs.

use kira_git_porcelain::review::{
    count_range_args, is_ancestor_args, merge_base_args, origin_head_args, parse_count,
};
use kira_svc_gitclient::Call;
use kira_svc_gitclient::catfile::CatError;
use kira_wire::codes;
use kira_wire::gitsession::RefsResult;
use kira_wire::porcelain::RefRow;

use crate::checks::valid_arg;
use crate::entry::RepoEntry;
use crate::error::GitError;
use crate::git::{line, unreadable};

/// A branch by its short name, a local one before a remote one.
pub fn find_branch_ref<'a>(refs: &'a RefsResult, short_name: &str) -> Option<&'a RefRow> {
    let mut rows = refs.branches.iter().chain(&refs.remote_branches);
    rows.find(|row| row.short_name == short_name)
}

impl RepoEntry {
    /// The common ancestor, `None` for unrelated histories.
    pub async fn merge_base(
        &self,
        call: &Call,
        base: &str,
        branch: &str,
    ) -> Result<Option<String>, GitError> {
        valid_arg("base", base)?;
        valid_arg("branch", branch)?;
        let key = (base.to_owned(), branch.to_owned());
        let generation = self.generation();
        if let Some((read, found)) = self.caches.merge_base.get(&key)
            && read == generation
        {
            return Ok(found);
        }
        let args = merge_base_args(base, branch);
        let output = self.read_allowing(call, self.dir(), args, &[0, 1]).await?;
        let found = (output.code == 0).then(|| line(&output.stdout));
        self.caches
            .merge_base
            .set(key, (generation, found.clone()), 1);
        Ok(found)
    }

    /// The commits of `branch` that `base` has not.
    pub async fn count_range(
        &self,
        call: &Call,
        base: &str,
        branch: &str,
    ) -> Result<i64, GitError> {
        valid_arg("base", base)?;
        valid_arg("branch", branch)?;
        let raw = self.read_one(call, count_range_args(base, branch)).await?;
        parse_count(&raw).map_err(unreadable)
    }

    /// Whether `a` is reachable from `b`; a name git cannot resolve reads as no.
    pub async fn is_ancestor(&self, call: &Call, a: &str, b: &str) -> Result<bool, GitError> {
        valid_arg("a", a)?;
        valid_arg("b", b)?;
        let args = is_ancestor_args(a, b);
        let output = self
            .read_allowing(call, self.dir(), args, &[0, 1, 128])
            .await?;
        Ok(output.code == 0)
    }

    pub async fn branch_tip(&self, call: &Call, branch: &str) -> Result<String, GitError> {
        let refs = self.refs(call).await?;
        let row = find_branch_ref(&refs, branch);
        row.map(|row| row.object_id.clone())
            .ok_or_else(|| GitError::new(codes::BAD_REQUEST, "gitsession: branch not found"))
    }

    /// The branch `origin/HEAD` names, empty when it names none.
    pub async fn origin_head(&self, call: &Call) -> Result<String, GitError> {
        self.meta_value("originHead", async {
            let args = origin_head_args();
            let output = self
                .read_allowing(call, self.dir(), args, &[0, 128])
                .await?;
            Ok(match output.code {
                0 => line(&output.stdout),
                _ => String::new(),
            })
        })
        .await
    }

    /// The blob id of each path at `rev`, in order; `None` for one that is not there.
    pub async fn blob_oids(
        &self,
        call: &Call,
        rev: &str,
        paths: &[String],
    ) -> Result<Vec<Option<String>>, GitError> {
        let session = self.cat_file()?;
        let revs: Vec<String> = paths.iter().map(|path| format!("{rev}:{path}")).collect();
        // The batch protocol takes a line per question, so a newline asks on its own.
        let batched: Vec<&String> = revs.iter().filter(|rev| !rev.contains('\n')).collect();
        let mut found = session
            .check_many(&call.ctx, &batched)
            .await
            .map_err(cat_error)?
            .into_iter();
        let mut oids = Vec::with_capacity(revs.len());
        for rev in &revs {
            oids.push(if rev.contains('\n') {
                match session.check_one_shot(&call.ctx, rev).await {
                    Ok(info) => Some(info.oid),
                    Err(CatError::Missing) => None,
                    Err(error) => return Err(cat_error(error)),
                }
            } else {
                found.next().flatten().map(|info| info.oid)
            });
        }
        Ok(oids)
    }
}

/// A failed `cat-file` question as a git error.
pub fn cat_error(error: CatError) -> GitError {
    match error {
        CatError::Git(error) => error.into(),
        error @ CatError::InvalidRev => GitError::new(codes::BAD_REQUEST, error.to_string()),
        CatError::Cancelled => GitError::new(codes::GIT_CANCELLED, error.to_string()),
        error => GitError::new(codes::GIT_UNKNOWN, error.to_string()),
    }
}
