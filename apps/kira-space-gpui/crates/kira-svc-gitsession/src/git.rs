//! Git runs of one repository: reads through the gate, writes in a session of their own.

use std::ffi::{OsStr, OsString};
use std::path::Path;

use kira_git_porcelain::records::RecordSplitter;
use kira_svc_gitclient::{Call, Output, Permit, Spec, checked};
use kira_wire::codes;

use crate::entry::RepoEntry;
use crate::error::GitError;

pub(crate) fn words(args: &[&str]) -> Vec<OsString> {
    args.iter().map(OsString::from).collect()
}

/// The NUL-ended records of `raw`.
pub(crate) fn records(raw: &[u8]) -> Result<Vec<Vec<u8>>, GitError> {
    let mut splitter = RecordSplitter::new(0);
    let records = splitter.push(raw).map_err(unreadable)?;
    match splitter.flush() {
        None => Ok(records),
        Some(rest) => Err(GitError::new(
            codes::GIT_UNKNOWN,
            format!(
                "gitsession: unterminated trailing bytes: {:?}",
                String::from_utf8_lossy(&rest)
            ),
        )),
    }
}

/// Output that git's parser refused.
pub(crate) fn unreadable(error: impl ToString) -> GitError {
    GitError::new(codes::GIT_UNKNOWN, error.to_string())
}

pub(crate) fn line(raw: &[u8]) -> String {
    String::from_utf8_lossy(raw).trim().to_owned()
}

impl RepoEntry {
    pub(crate) async fn read_permit(&self, call: &Call) -> Result<Permit<'_>, GitError> {
        let permit = self.repo.read(&call.ctx).await;
        permit.map_err(|cancelled| GitError::new(codes::GIT_CANCELLED, cancelled.to_string()))
    }

    /// Refused after a teardown, which gave its own permit back: no write may follow it.
    pub(crate) async fn write_permit(&self, call: &Call) -> Result<Permit<'_>, GitError> {
        let permit = self.repo.write(&call.ctx).await;
        let permit = permit
            .map_err(|cancelled| GitError::new(codes::GIT_CANCELLED, cancelled.to_string()))?;
        if self.is_torn_down() {
            return Err(GitError::torn_down());
        }
        Ok(permit)
    }

    /// One run with no permit: the caller holds one, or needs none. An exit code is no error.
    pub(crate) async fn spawn_git(&self, call: &Call, spec: Spec) -> Result<Output, GitError> {
        let runner = self.repo.runner();
        Ok(runner.run(call, &self.repo.git(), spec).await?)
    }

    /// A read that no permit covers; `ok` are the exit codes that answer a question.
    pub(crate) async fn query(
        &self,
        call: &Call,
        dir: &Path,
        args: Vec<OsString>,
        ok: &[i32],
    ) -> Result<Output, GitError> {
        let spec = Spec {
            dir: Some(dir.to_path_buf()),
            args: args.clone(),
            read_only: true,
            ok_exits: ok.to_vec(),
            ..Spec::default()
        };
        let runner = self.repo.runner();
        let result = runner.run(call, &self.repo.git(), spec).await;
        match result {
            Ok(output) if !call.ctx.is_cancelled() && ok.contains(&output.code) => Ok(output),
            result => Ok(checked(call, &args, result)?),
        }
    }

    /// [`RepoEntry::query`] under a read permit.
    pub(crate) async fn read_allowing(
        &self,
        call: &Call,
        dir: &Path,
        args: Vec<OsString>,
        ok: &[i32],
    ) -> Result<Output, GitError> {
        let _permit = self.read_permit(call).await?;
        self.query(call, dir, args, ok).await
    }

    pub(crate) async fn read_in(
        &self,
        call: &Call,
        dir: &Path,
        args: Vec<OsString>,
    ) -> Result<Vec<u8>, GitError> {
        Ok(self.read_allowing(call, dir, args, &[0]).await?.stdout)
    }

    /// Standard output of a read in the repository.
    pub async fn read_one(&self, call: &Call, args: Vec<OsString>) -> Result<Vec<u8>, GitError> {
        self.read_in(call, self.dir(), args).await
    }

    /// [`RepoEntry::read_one`] for a command whose exit code answers a question.
    pub async fn read_exits(
        &self,
        call: &Call,
        args: Vec<OsString>,
        allowed: &[i32],
    ) -> Result<Vec<u8>, GitError> {
        let output = self.read_allowing(call, self.dir(), args, allowed).await?;
        Ok(output.stdout)
    }

    /// A write's spec: a session of its own, so no prompt or merge driver can hang the gate.
    pub(crate) fn write_spec(&self, dir: &Path, args: &[impl AsRef<OsStr>]) -> Spec {
        Spec {
            dir: Some(dir.to_path_buf()),
            args: args.iter().map(|arg| arg.as_ref().to_owned()).collect(),
            session: true,
            ..Spec::default()
        }
    }
}
