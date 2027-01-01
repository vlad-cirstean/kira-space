//! Why a call on the sessions failed. The control link maps these to protocol codes.

use std::fmt;
use std::io;

#[derive(Debug)]
pub enum Error {
    /// A spawn needs argv and mode `pty` or `pipe`.
    BadSpec,
    BadSession,
    /// The session exists with a different spec.
    SpecConflict,
    /// The session's child still runs.
    Running,
    NoSession,
    Closed,
    Exited,
    NotPty,
    InputBacklog,
    Journal,
    Io(io::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::BadSpec => "runner: spawn needs argv and mode pty or pipe",
            Self::BadSession => "runner: invalid session id",
            Self::SpecConflict => "runner: session exists with a different spec",
            Self::Running => "runner: session still running",
            Self::NoSession => "runner: no such session",
            Self::Closed => "runner: manager closed",
            Self::Exited => "runner: session exited",
            Self::NotPty => "runner: session has no terminal",
            Self::InputBacklog => "runner: session input queue full",
            Self::Journal => "runner: journal failed",
            Self::Io(error) => return write!(f, "runner: {error}"),
        })
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            _ => None,
        }
    }
}
