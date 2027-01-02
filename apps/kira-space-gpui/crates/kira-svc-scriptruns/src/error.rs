//! Why a call on script runs failed.

use std::error::Error;
use std::fmt;

use kira_svc_scripts::model::StoreError;
use kira_wire::codes;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorKind {
    Internal,
    /// A call that breaks the contract.
    Contract,
    BadRequest,
    NotFound,
    Conflict,
    Unavailable,
    SecretStore,
}

impl ErrorKind {
    pub fn code(self) -> &'static str {
        match self {
            Self::Internal => codes::INTERNAL,
            Self::Contract => codes::CONTRACT,
            Self::BadRequest => codes::BAD_REQUEST,
            Self::NotFound => codes::NOT_FOUND,
            Self::Conflict => codes::CONFLICT,
            Self::Unavailable => codes::UNAVAILABLE,
            Self::SecretStore => codes::SECRET_STORE,
        }
    }
}

/// `message` is what the user reads: catalog text, naming a folder, agent or id and never a value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunError {
    pub kind: ErrorKind,
    pub message: String,
}

impl RunError {
    pub fn new(kind: ErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }

    pub fn bad_request(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::BadRequest, message)
    }

    pub fn internal(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Internal, message)
    }
}

impl fmt::Display for RunError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl Error for RunError {}

impl From<StoreError> for RunError {
    fn from(error: StoreError) -> Self {
        Self::internal(error.to_string())
    }
}
