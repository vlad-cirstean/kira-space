use kira_git_porcelain::diff::{ParsedBody, file_diff_args, parse_file_diff_body};
use kira_svc_gitclient::Call;
use kira_svc_gitclient::catfile::CatError;
use kira_wire::gitsession::FileDiffResult;
use kira_wire::porcelain::{FileDiffBody, FileDiffBodyKind};

use super::bad_request;
use crate::base::cat_error;
use crate::checks::valid_arg;
use crate::entry::RepoEntry;
use crate::error::GitError;
use crate::git::unreadable;

/// One file's patch over this is answered as too large.
pub const MAX_PATCH_BYTES: u64 = 1 << 20;

/// One file's patch as an answer, with the size of the raw output it came from.
#[derive(Clone, Debug, Default)]
pub struct PatchBody {
    pub body: FileDiffBody,
    pub bytes: u64,
}

fn body(kind: FileDiffBodyKind) -> FileDiffBody {
    FileDiffBody {
        kind,
        ..FileDiffBody::default()
    }
}

impl RepoEntry {
    /// `None` for an object that is not there, as the side of an added or deleted binary.
    async fn blob_size(&self, call: &Call, oid: &str) -> Result<Option<i64>, GitError> {
        match self.cat_file()?.check(&call.ctx, oid).await {
            Ok(info) => Ok(i64::try_from(info.size).ok()),
            Err(CatError::Missing) => Ok(None),
            Err(error) => Err(cat_error(error)),
        }
    }

    async fn diff_body(&self, call: &Call, raw: &[u8]) -> Result<FileDiffBody, GitError> {
        Ok(match parse_file_diff_body(raw).map_err(unreadable)? {
            ParsedBody::Text(hunks) => FileDiffBody {
                hunks,
                ..body(FileDiffBodyKind::TEXT)
            },
            ParsedBody::Empty(reason) => FileDiffBody {
                reason: reason.as_str().to_owned(),
                ..body(FileDiffBodyKind::EMPTY)
            },
            ParsedBody::LfsPointer { oid, bytes } => FileDiffBody {
                oid,
                bytes,
                ..body(FileDiffBodyKind::LFS_POINTER)
            },
            ParsedBody::Binary { old_oid, new_oid } => FileDiffBody {
                old_bytes: self.blob_size(call, &old_oid).await?,
                new_bytes: self.blob_size(call, &new_oid).await?,
                ..body(FileDiffBodyKind::BINARY)
            },
        })
    }

    /// The patch of `path` between two commits; `from` is none for a root commit.
    pub async fn patch(
        &self,
        call: &Call,
        from: Option<&str>,
        to: &str,
        path: &[u8],
        original_path: Option<&[u8]>,
    ) -> Result<PatchBody, GitError> {
        if let Some(from) = from {
            valid_arg("from", from)?;
        }
        valid_arg("to", to)?;
        let args = file_diff_args(from, to, path, original_path);
        let raw = self.read_one(call, args).await?;
        self.patch_of(call, &raw).await
    }

    /// [`RepoEntry::patch`] between two commit ids, kept: they and the path fix it.
    pub async fn commit_patch(
        &self,
        call: &Call,
        from: &str,
        to: &str,
        path: &str,
    ) -> Result<PatchBody, GitError> {
        let key = (from.to_owned(), to.to_owned(), path.to_owned());
        if let Some((body, bytes)) = self.caches.diff.get(&key) {
            return Ok(PatchBody { body, bytes });
        }
        let found = self
            .patch(call, Some(from), to, path.as_bytes(), None)
            .await?;
        let kept = (found.body.clone(), found.bytes);
        self.caches.diff.set(key, kept, found.bytes);
        Ok(found)
    }

    /// Raw `git diff` output of one file as an answer, too large over [`MAX_PATCH_BYTES`].
    pub async fn patch_of(&self, call: &Call, raw: &[u8]) -> Result<PatchBody, GitError> {
        let bytes = raw.len() as u64;
        let body = if bytes > MAX_PATCH_BYTES {
            FileDiffBody {
                bytes: i64::try_from(bytes).unwrap_or(i64::MAX),
                limit_bytes: i64::try_from(MAX_PATCH_BYTES).unwrap_or(i64::MAX),
                ..body(FileDiffBodyKind::TOO_LARGE)
            }
        } else {
            self.diff_body(call, raw).await?
        };
        Ok(PatchBody { body, bytes })
    }

    /// `commit.fileDiff`, and the size of the raw patch, which the caller's own limit reads.
    pub async fn file_diff(
        &self,
        call: &Call,
        sha: &str,
        path: &str,
        original_path: Option<&str>,
        parent_index: i64,
    ) -> Result<(FileDiffResult, u64), GitError> {
        let detail = self.commit_detail(call, sha, parent_index).await?;
        let change = detail.files.into_iter().find(|change| change.path == path);
        let Some(change) = change else {
            return Err(bad_request(
                "gitsession: path is not one of this commit's changed files",
            ));
        };
        let base = usize::try_from(parent_index)
            .ok()
            .and_then(|at| detail.parents.get(at).cloned());
        let result = |body, change| FileDiffResult {
            sha: sha.to_owned(),
            parent_index,
            base_sha: base.clone(),
            change,
            body,
        };
        // Two commits and a path fix a patch, so a ref move never drops it.
        let key = (
            base.clone().unwrap_or_default(),
            detail.sha.clone(),
            path.to_owned(),
        );
        if let Some((body, bytes)) = self.caches.diff.get(&key) {
            return Ok((result(body, change), bytes));
        }
        let original = change.original_path.as_deref().or(original_path);
        let PatchBody {
            body: parsed,
            bytes,
        } = self
            .patch(
                call,
                base.as_deref(),
                &detail.sha,
                path.as_bytes(),
                original.map(str::as_bytes),
            )
            .await?;
        self.caches.diff.set(key, (parsed.clone(), bytes), bytes);
        Ok((result(parsed, change), bytes))
    }
}
