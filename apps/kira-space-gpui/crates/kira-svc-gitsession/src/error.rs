use std::fmt;

use kira_service::ServiceError;
use kira_svc_gitclient::{ErrorKind, RunError};
use kira_wire::codes;

/// A failed request: the wire code and the text, with git's failure behind it.
#[derive(Debug)]
pub struct GitError {
    code: &'static str,
    message: String,
    source: Option<Box<RunError>>,
}

impl GitError {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            source: None,
        }
    }

    /// The request raced a close or a teardown, which the client tells from a server fault.
    pub fn torn_down() -> Self {
        Self::new(
            codes::CONFLICT,
            "gitsession: repository entry has been torn down",
        )
    }

    pub(crate) fn not_held() -> Self {
        Self::new(
            codes::CONFLICT,
            "gitsession: repository is not open on this connection",
        )
    }

    pub fn code(&self) -> &'static str {
        self.code
    }

    pub fn message(&self) -> &str {
        &self.message
    }
}

impl fmt::Display for GitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for GitError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.source
            .as_deref()
            .map(|source| source as &(dyn std::error::Error + 'static))
    }
}

/// A panic in blocking work, or a backend that is ending.
impl From<ServiceError> for GitError {
    fn from(error: ServiceError) -> Self {
        Self::new(codes::INTERNAL, error.into_wire().message)
    }
}

impl From<RunError> for GitError {
    fn from(error: RunError) -> Self {
        let code = match error.kind {
            ErrorKind::NotARepository => codes::GIT_NOT_A_REPOSITORY,
            ErrorKind::PermissionDenied => codes::GIT_PERMISSION_DENIED,
            ErrorKind::Cancelled => codes::GIT_CANCELLED,
            ErrorKind::Timeout => codes::GIT_TIMEOUT,
            ErrorKind::Unknown => codes::GIT_UNKNOWN,
        };
        Self {
            code,
            message: error.to_string(),
            source: Some(Box::new(error)),
        }
    }
}
