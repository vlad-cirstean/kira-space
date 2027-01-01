//! Errors as the Go repos word them, each prefix kept.

use std::fmt::Display;

use kira_service::{ServiceError, codes};

pub(crate) fn internal(what: &str, error: impl Display) -> ServiceError {
    ServiceError::new(codes::INTERNAL, format!("{what}: {error}"))
}
