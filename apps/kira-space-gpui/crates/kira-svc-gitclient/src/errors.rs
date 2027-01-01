//! Why a git run failed, read from its exit code and its English stderr.

use std::error::Error;
use std::ffi::OsStr;
use std::fmt;
use std::io;

use crate::run::{Call, Output};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorKind {
    NotARepository,
    PermissionDenied,
    /// The caller gave up: no failure.
    Cancelled,
    Timeout,
    Unknown,
}

impl ErrorKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NotARepository => "notARepository",
            Self::PermissionDenied => "permissionDenied",
            Self::Cancelled => "cancelled",
            Self::Timeout => "timeout",
            Self::Unknown => "unknown",
        }
    }
}

/// Why a run was given up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    Cancelled,
    TimedOut,
}

const DIR_MISSING: &str = "working directory no longer exists";

#[derive(Debug)]
pub struct RunError {
    pub kind: ErrorKind,
    /// The caller's arguments, without the ones every command gets.
    pub command: Vec<String>,
    pub exit_code: i32,
    /// Trimmed; all of it, while the message shows its first line.
    pub stderr: String,
    pub cause: Option<io::Error>,
}

impl RunError {
    pub fn new(kind: ErrorKind, args: &[impl AsRef<OsStr>], cause: Option<io::Error>) -> Self {
        Self {
            kind,
            command: args
                .iter()
                .map(|arg| arg.as_ref().to_string_lossy().into_owned())
                .collect(),
            exit_code: 0,
            stderr: String::new(),
            cause,
        }
    }

    pub(crate) fn cancelled(args: &[impl AsRef<OsStr>]) -> Self {
        Self::new(
            ErrorKind::Cancelled,
            args,
            Some(io::Error::new(
                io::ErrorKind::Interrupted,
                "context canceled",
            )),
        )
    }

    pub(crate) fn dir_missing(args: &[impl AsRef<OsStr>]) -> Self {
        Self::new(
            ErrorKind::NotARepository,
            args,
            Some(io::Error::new(io::ErrorKind::NotFound, DIR_MISSING)),
        )
    }

    /// The first line of stderr, the cause, or the exit code: what the message ends with.
    pub fn summary(&self) -> String {
        if let Some(line) = self
            .stderr
            .split('\n')
            .map(str::trim)
            .find(|line| !line.is_empty())
        {
            return line.to_owned();
        }
        match &self.cause {
            Some(cause) => cause.to_string(),
            None => format!("exited {}", self.exit_code),
        }
    }
}

impl fmt::Display for RunError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "git {} failed ({}): {}",
            self.command.join(" "),
            self.kind.as_str(),
            self.summary()
        )
    }
}

impl Error for RunError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        self.cause
            .as_ref()
            .map(|cause| cause as &(dyn Error + 'static))
    }
}

/// An output of exit 0, else the error. A run that was given up is that, whatever it answered.
pub fn classify(
    stopped: Option<Stop>,
    args: &[impl AsRef<OsStr>],
    result: Result<Output, RunError>,
) -> Result<Output, RunError> {
    if let Some(stop) = stopped {
        let (kind, reason) = match stop {
            Stop::Cancelled => (ErrorKind::Cancelled, "context canceled"),
            Stop::TimedOut => (ErrorKind::Timeout, "context deadline exceeded"),
        };
        let cause = result.err().and_then(|error| error.cause);
        let cause = cause.unwrap_or_else(|| io::Error::new(io::ErrorKind::Interrupted, reason));
        return Err(RunError::new(kind, args, Some(cause)));
    }
    let output = result?;
    if output.code == 0 {
        return Ok(output);
    }
    let text = String::from_utf8_lossy(&output.stderr);
    let lower = text.to_lowercase();
    let kind = if lower.contains("not a git repository") {
        ErrorKind::NotARepository
    } else if lower.contains("permission denied") || lower.contains("operation not permitted") {
        ErrorKind::PermissionDenied
    } else {
        ErrorKind::Unknown
    };
    let mut error = RunError::new(kind, args, None);
    error.exit_code = output.code;
    text.trim().clone_into(&mut error.stderr);
    Err(error)
}

/// [`classify`] of a run under `call`.
pub fn checked(
    call: &Call,
    args: &[impl AsRef<OsStr>],
    result: Result<Output, RunError>,
) -> Result<Output, RunError> {
    classify(
        call.ctx.is_cancelled().then_some(Stop::Cancelled),
        args,
        result,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn output(code: i32, stderr: &str) -> Result<Output, RunError> {
        Ok(Output {
            code,
            stderr: stderr.into(),
            ..Output::default()
        })
    }

    fn failed(code: i32, stderr: &str, args: &[&str]) -> RunError {
        classify(None, args, output(code, stderr)).expect_err("a failure")
    }

    #[test]
    fn classify_success() {
        assert!(classify(None, &["status"], output(0, "")).is_ok());
    }

    #[test]
    fn classify_not_a_repository() {
        let error = failed(
            128,
            "fatal: not a git repository (or any of the parent directories): .git\n",
            &["rev-parse"],
        );
        assert_eq!(error.kind, ErrorKind::NotARepository);
    }

    #[test]
    fn classify_permission_denied() {
        let error = failed(
            128,
            "error: cannot open .git/index: Permission denied\n",
            &["status"],
        );
        assert_eq!(error.kind, ErrorKind::PermissionDenied);
    }

    #[test]
    fn classify_unknown_falls_through() {
        let error = failed(
            1,
            "fatal: something this package has never seen\n",
            &["status"],
        );
        assert_eq!(error.kind, ErrorKind::Unknown);
        assert_eq!(
            error.to_string(),
            "git status failed (unknown): fatal: something this package has never seen"
        );
    }

    #[test]
    fn summary_is_the_first_non_empty_stderr_line() {
        let error = failed(
            1,
            "\nerror: hook declined\nremote: see https://example\n",
            &["push"],
        );
        assert_eq!(
            error.to_string(),
            "git push failed (unknown): error: hook declined"
        );
        assert_eq!(
            error.stderr,
            "error: hook declined\nremote: see https://example"
        );
    }

    #[test]
    fn summary_falls_back_to_the_exit_code() {
        let error = failed(2, "", &["merge-tree"]);
        assert_eq!(
            error.to_string(),
            "git merge-tree failed (unknown): exited 2"
        );
    }

    #[test]
    fn classify_cancelled_before_exit_code() {
        let error =
            classify(Some(Stop::Cancelled), &["log"], output(0, "")).expect_err("cancelled");
        assert_eq!(error.kind, ErrorKind::Cancelled);
    }

    #[test]
    fn classify_deadline_exceeded() {
        let error = classify(Some(Stop::TimedOut), &["log"], output(0, "")).expect_err("timeout");
        assert_eq!(error.kind, ErrorKind::Timeout);
    }

    #[test]
    fn classify_spawn_failure() {
        let spawn = io::Error::new(
            io::ErrorKind::NotFound,
            "executable file not found in $PATH",
        );
        let failure = RunError::new(ErrorKind::Unknown, &["--version"], Some(spawn));
        let error = classify(None, &["--version"], Err(failure)).expect_err("a failure");
        assert_eq!(error.kind, ErrorKind::Unknown);
        let source = error.source().expect("source").to_string();
        assert_eq!(source, "executable file not found in $PATH");
    }
}
