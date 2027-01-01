//! Running the user's `git`: one place that starts it, what is recorded of a run, the repository's
//! read and write gate, and the long-lived readers. Arguments and parsers are
//! `kira-git-porcelain`'s.

#![forbid(unsafe_code)]

mod errors;
mod run;

pub use errors::{ErrorKind, RunError, Stop, checked, classify};
pub use run::{
    Call, End, Input, OnStderr, Output, Process, Reader, Runner, Spec, UserRunner, Writer,
    host_argv, pin_common_dir,
};
