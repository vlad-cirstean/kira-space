//! What a method of the app that has no Rust service yet answers.

use crate::error::ServiceError;

pub const NOT_PORTED: &str = "E_NOT_PORTED";

pub(crate) fn not_ported(method: &str) -> ServiceError {
    ServiceError::new(NOT_PORTED, format!("{method} is not ported yet"))
}
