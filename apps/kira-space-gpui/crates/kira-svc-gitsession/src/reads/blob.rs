use std::path::{Path, PathBuf};

use kira_files::Service;
use kira_git_porcelain::blame::{blame_line_args, parse_blame_line};
use kira_git_porcelain::diff::{
    ParsedBody, has_deleted_post_image, parse_file_diff_body, worktree_diff_args,
};
use kira_svc_gitclient::Call;
use kira_svc_gitclient::catfile::{CatError, DEFAULT_MAX_BLOB};
use kira_wire::gitsession::{BlobResult, GoToTarget};
use kira_wire::porcelain::{BlameLine, DiffHunk};

use super::bad_request;
use super::diff::MAX_PATCH_BYTES;
use crate::base::cat_error;
use crate::entry::RepoEntry;
use crate::error::GitError;
use crate::git::{line, unreadable, words};

/// A NUL this early makes a blob binary.
const SNIFF: usize = 8192;

/// `path` under `root`, and the same relative to it. By name alone: it keeps a request inside the
/// worktree it names.
fn within(root: &Path, path: &str) -> Result<(PathBuf, Vec<u8>), GitError> {
    use std::os::unix::ffi::{OsStrExt as _, OsStringExt as _};
    let joined = format!("{}/{path}", root.to_string_lossy());
    let absolute = PathBuf::from(std::ffi::OsString::from_vec(kira_base::path::clean(
        joined.as_bytes(),
    )));
    let root = PathBuf::from(std::ffi::OsString::from_vec(kira_base::path::clean(
        root.as_os_str().as_bytes(),
    )));
    match absolute.strip_prefix(&root) {
        Ok(relative) => {
            let relative = relative.as_os_str().as_bytes().to_vec();
            Ok((absolute, relative))
        }
        Err(_) => Err(bad_request("gitsession: path escapes the repository root")),
    }
}

fn blob_answer(kind: &str) -> BlobResult {
    BlobResult {
        kind: kind.to_owned(),
        ..BlobResult::default()
    }
}

fn unavailable(reason: &str) -> GoToTarget {
    GoToTarget {
        kind: "unavailable".to_owned(),
        reason: reason.to_owned(),
        ..GoToTarget::default()
    }
}

impl RepoEntry {
    /// `file.read`: the blob `rev:path`. A binary one is named, not sent.
    pub async fn blob(&self, call: &Call, rev: &str, path: &str) -> Result<BlobResult, GitError> {
        let spec = format!("{rev}:{path}");
        let session = self.cat_file()?;
        // A newline would make the batch answer twice and shift every later answer.
        let read = if spec.contains('\n') {
            session.read_one_shot(&call.ctx, &spec).await
        } else {
            session.read(&call.ctx, &spec).await
        };
        match read {
            Ok((_, content)) if content.iter().take(SNIFF).any(|&byte| byte == 0) => {
                Ok(blob_answer("binary"))
            }
            Ok((_, content)) => Ok(BlobResult {
                content: String::from_utf8_lossy(&content).into_owned(),
                ..blob_answer("found")
            }),
            Err(CatError::Missing) => Ok(blob_answer("missing")),
            Err(CatError::TooLarge(info)) => Ok(BlobResult {
                bytes: i64::try_from(info.size).unwrap_or(i64::MAX),
                limit_bytes: i64::try_from(DEFAULT_MAX_BLOB).unwrap_or(i64::MAX),
                ..blob_answer("tooLarge")
            }),
            Err(error) => Err(cat_error(error)),
        }
    }

    /// `file.goToTarget`: the file on disk when it is there, else the object database.
    pub async fn go_to_target(
        &self,
        call: &Call,
        rev: &str,
        path: &str,
    ) -> Result<GoToTarget, GitError> {
        match &self.repo.identity.root {
            Some(root) => self.go_to_target_in(call, root, rev, path).await,
            None => self.historical(call, rev, path).await,
        }
    }

    /// [`RepoEntry::go_to_target`] against the worktree at `dir`.
    pub async fn go_to_target_in(
        &self,
        call: &Call,
        dir: &Path,
        rev: &str,
        path: &str,
    ) -> Result<GoToTarget, GitError> {
        let (absolute, _) = within(dir, path)?;
        let file = absolute.clone();
        let found = call
            .ctx
            .blocking(move || Service::host().stat(&file).is_ok());
        if !found.await? {
            return self.historical(call, rev, path).await;
        }
        Ok(GoToTarget {
            kind: "live".to_owned(),
            abs_path: absolute.to_string_lossy().into_owned(),
            hunks: self.drift(call, dir, rev, path).await,
            ..GoToTarget::default()
        })
    }

    async fn historical(&self, call: &Call, rev: &str, path: &str) -> Result<GoToTarget, GitError> {
        Ok(match self.blob(call, rev, path).await?.kind.as_str() {
            "missing" => unavailable("notInRevision"),
            "binary" => unavailable("binary"),
            "tooLarge" => unavailable("tooLarge"),
            _ => GoToTarget {
                kind: "historical".to_owned(),
                rev: self.commit_of(call, rev).await,
                path: path.to_owned(),
                ..GoToTarget::default()
            },
        })
    }

    /// The commit `rev` names now, so a tab on a branch keeps that commit's bytes.
    async fn commit_of(&self, call: &Call, rev: &str) -> String {
        let commit = format!("{rev}^{{commit}}");
        let args = words(&["rev-parse", "--verify", "-q", "--end-of-options", &commit]);
        match self.read_one(call, args).await {
            Ok(raw) if !line(&raw).is_empty() => line(&raw),
            _ => rev.to_owned(),
        }
    }

    /// How the file on disk moved since `rev`, to place a line. Any failure is no hunks.
    async fn drift(&self, call: &Call, dir: &Path, rev: &str, path: &str) -> Vec<DiffHunk> {
        let args = worktree_diff_args(rev, path.as_bytes());
        let Ok(raw) = self.read_in(call, dir, args).await else {
            return Vec::new();
        };
        if raw.is_empty() || raw.len() as u64 > MAX_PATCH_BYTES || has_deleted_post_image(&raw) {
            return Vec::new();
        }
        match parse_file_diff_body(&raw) {
            Ok(ParsedBody::Text(hunks)) => hunks,
            _ => Vec::new(),
        }
    }

    async fn blame(
        &self,
        call: &Call,
        dir: &Path,
        rev: Option<&str>,
        path: &str,
        number: u32,
    ) -> Result<BlameLine, GitError> {
        let (_, relative) = within(dir, path)?;
        let args = blame_line_args(rev, &relative, number);
        parse_blame_line(&self.read_in(call, dir, args).await?).map_err(unreadable)
    }

    /// Blames a line at `rev`, or in the working tree. Never cached: the tree has no stable key.
    pub async fn blame_line(
        &self,
        call: &Call,
        rev: Option<&str>,
        path: &str,
        number: u32,
    ) -> Result<BlameLine, GitError> {
        let root = self.repo.identity.root.clone().unwrap_or_default();
        self.blame(call, &root, rev, path, number).await
    }

    /// Blames a line in the working tree of the worktree at `dir`.
    pub async fn blame_line_in(
        &self,
        call: &Call,
        dir: &Path,
        path: &str,
        number: u32,
    ) -> Result<BlameLine, GitError> {
        self.blame(call, dir, None, path, number).await
    }
}
