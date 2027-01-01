//! Why a sandbox was not made. No message carries a proxy address or a token.

use std::fmt;
use std::io;

use kira_files::FileError;
use kira_messages::messages::catalog::backend::SPACE_ADE_SANDBOX_NO_SANDBOX_EXEC_BODY;
use kira_messages::text::backend::SpaceAdeSandboxProfileInvalidBody;

#[derive(Debug)]
pub enum SandboxError {
    /// The access is off, so there is no policy.
    NoAccess,
    NoWorktree,
    NotAbsolute(String),
    Worktree {
        path: String,
        source: FileError,
    },
    RunDir {
        path: String,
        source: FileError,
    },
    /// An extra path that covers the home, the keychains or the agent's config.
    Forbidden(String),
    DenyWrite {
        path: String,
        source: FileError,
    },
    NoDirs,
    /// A `.git` file that names no git dir this can follow.
    GitPointer(String),
    /// A profile is text, so a path it names has to be.
    NotText(String),
    File(FileError),
    Proxy(io::Error),
    NoSandboxExec,
    ProfileInvalid(String),
}

impl fmt::Display for SandboxError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoAccess => f.write_str("agentsandbox: no policy for access off"),
            Self::NoWorktree => f.write_str("agentsandbox: a policy needs a worktree"),
            Self::NotAbsolute(path) => write!(f, "path {path:?} is not absolute"),
            Self::Worktree { path, source } => write!(f, "agentsandbox: worktree {path}: {source}"),
            Self::RunDir { path, source } => write!(f, "agentsandbox: run dir {path}: {source}"),
            Self::Forbidden(path) => write!(f, "agentsandbox: path {path:?} is not allowed"),
            Self::DenyWrite { path, source } => {
                write!(f, "agentsandbox: deny write {path}: {source}")
            }
            Self::NoDirs => f.write_str("agentsandbox: scratch and cache directories are required"),
            Self::GitPointer(path) => {
                write!(f, "agentsandbox: {path} is not a gitdir pointer")
            }
            Self::NotText(path) => write!(f, "agentsandbox: path {path:?} is not UTF-8"),
            Self::File(source) => source.fmt(f),
            Self::Proxy(source) => write!(f, "agentsandbox: proxy: {source}"),
            Self::NoSandboxExec => f.write_str(SPACE_ADE_SANDBOX_NO_SANDBOX_EXEC_BODY.text()),
            Self::ProfileInvalid(detail) => SpaceAdeSandboxProfileInvalidBody { detail }.fmt(f),
        }
    }
}

impl std::error::Error for SandboxError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Worktree { source, .. }
            | Self::RunDir { source, .. }
            | Self::DenyWrite { source, .. }
            | Self::File(source) => Some(source),
            Self::Proxy(source) => Some(source),
            _ => None,
        }
    }
}

impl From<FileError> for SandboxError {
    fn from(source: FileError) -> Self {
        Self::File(source)
    }
}
