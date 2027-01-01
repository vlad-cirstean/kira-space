//! Why a sync call failed, in the catalog's words.

use kira_messages::message::Message;
use kira_messages::messages::catalog::backend as catalog;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorKind {
    BadRequest,
    NotFound,
    Conflict,
    Internal,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SyncError {
    pub kind: ErrorKind,
    /// The catalog key.
    pub key: &'static str,
    /// The text a user reads.
    pub message: String,
    /// For the log only.
    pub cause: Option<String>,
}

impl SyncError {
    pub fn new(kind: ErrorKind, message: Message) -> Self {
        Self::with_text(kind, message.key(), message.text().to_owned())
    }

    /// For a message with placeholders, already filled.
    pub fn with_text(kind: ErrorKind, key: &'static str, message: String) -> Self {
        Self {
            kind,
            key,
            message,
            cause: None,
        }
    }

    pub fn internal(cause: impl std::fmt::Display) -> Self {
        let mut error = Self::new(
            ErrorKind::Internal,
            catalog::SPACE_CONFIG_SYNC_INTERNAL_BODY,
        );
        error.cause = Some(cause.to_string());
        error
    }
}

impl std::fmt::Display for SyncError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.cause {
            Some(cause) => write!(f, "{}: {cause}", self.key),
            None => f.write_str(self.key),
        }
    }
}

impl std::error::Error for SyncError {}
