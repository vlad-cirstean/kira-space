//! The text a view shows for a failed call.

use kira_backend::CallError;

/// The backend's message; a contract violation (a Kira bug) gets a fixed sentence.
pub fn error_text(error: &CallError) -> String {
    match error {
        CallError::Remote(wire) if wire.code == "E_CONTRACT" => {
            kira_i18n::messages::contract_error(&wire.message)
        }
        CallError::Remote(wire) => wire.message.clone(),
        other => other.to_string(),
    }
}

/// Whether the backend failed the call with this code.
pub fn has_code(error: &CallError, code: &str) -> bool {
    matches!(error, CallError::Remote(wire) if wire.code == code)
}

/// Whether a failed load offers Retry. A code outside the list is retryable.
pub fn is_retryable(error: &CallError) -> bool {
    !matches!(error, CallError::Remote(wire) if matches!(
        wire.code.as_str(),
        "E_NOT_FOUND"
            | "E_CONTRACT"
            | "E_BAD_REQUEST"
            | "E_FORBIDDEN"
            | "E_UNAUTHORIZED"
            | "E_UNSUPPORTED"
            | "E_READ_ONLY"
            | "E_TOO_LARGE"
            | "E_CONFLICT"
    ))
}
