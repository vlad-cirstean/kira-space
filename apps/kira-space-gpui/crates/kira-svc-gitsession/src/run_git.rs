//! A git command an agent asks for.

use std::ffi::OsString;
use std::path::Path;

use kira_svc_gitclient::{Call, Output, RunError, Spec};

use crate::entry::RepoEntry;
use crate::error::GitError;

/// How the command runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GitRunKind {
    /// Outside the gate, taking no lock of git's.
    Read,
    /// Under a write permit.
    Write,
    /// A fetch or push: a session of its own, outside the gate.
    Remote,
}

/// How much of the output is kept, as everywhere a command's output is.
const STDOUT_TAIL: usize = 2 << 20;

impl RepoEntry {
    /// `args` exclude `-C`. A non-zero exit is no error; the caller reads it.
    pub async fn run_git(
        self: &std::sync::Arc<Self>,
        call: &Call,
        dir: &Path,
        args: Vec<OsString>,
        env: Vec<(OsString, OsString)>,
        kind: GitRunKind,
    ) -> Result<Output, GitError> {
        let spec = Spec {
            dir: Some(dir.to_path_buf()),
            args,
            env,
            stdout_tail: Some(STDOUT_TAIL),
            read_only: kind == GitRunKind::Read,
            session: kind != GitRunKind::Read,
            ..Spec::default()
        };
        if kind == GitRunKind::Read {
            return self.spawn_git(call, spec).await;
        }
        let (entry, call) = (self.clone(), call.clone());
        self.own_task("git run", async move {
            let _stale = entry.invalidate_on_drop();
            let _permit = match kind {
                GitRunKind::Write => Some(entry.write_permit(&call).await?),
                _ => None,
            };
            let runner = entry.repo.runner();
            let output: Result<Output, RunError> = runner.run(&call, &entry.repo.git(), spec).await;
            Ok(output?)
        })
        .await
    }
}
