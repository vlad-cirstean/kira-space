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
