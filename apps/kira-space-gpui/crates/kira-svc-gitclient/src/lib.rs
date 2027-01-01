//! Running the user's `git`: one place that starts it, what is recorded of a run, the repository's
//! read and write gate, and the long-lived readers. Arguments and parsers are
//! `kira-git-porcelain`'s.

#![forbid(unsafe_code)]

pub mod catfile;
mod discovery;
mod errors;
pub mod logsession;
mod recording;
mod repo;
mod run;
mod watcher;

pub use discovery::{
    DarwinLocator, Discovery, GitLocator, REQUIRED_VERSION, host_locator, platform_locator,
};
pub use errors::{ErrorKind, RunError, Stop, checked, classify};
pub use recording::RecordingRunner;
pub use repo::{
    Gate, GateCancelled, Identity, Permit, Repo, identify, resolve_head, short_sha,
    worktree_identity,
};
pub use run::{
    Call, End, Input, OnStderr, Output, Process, Reader, Runner, Spec, UserRunner, Writer,
    host_argv, pin_common_dir,
};
pub use watcher::{Signal, watch};
