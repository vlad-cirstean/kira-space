//! What a request has to hold before anything is looked up or run.

use kira_git_porcelain::path::clean_nfc;
use kira_service::ServiceError;

fn joined(names: &[&str]) -> String {
    match names {
        [rest @ .., last] if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        _ => names.concat(),
    }
}

/// `fields` are wire names with their values, named in this order.
pub(crate) fn require(op: &str, fields: &[(&str, &str)]) -> Result<(), ServiceError> {
    let missing: Vec<&str> = fields
        .iter()
        .filter(|(_, value)| value.is_empty())
        .map(|&(name, _)| name)
        .collect();
    if missing.is_empty() {
        return Ok(());
    }
    let verb = if missing.len() > 1 { "are" } else { "is" };
    Err(ServiceError::contract(format!(
        "gitrpc: {op}: {} {verb} required",
        joined(&missing)
    )))
}

/// A value that reaches git as an argument of its own, which a leading `-` would make an option.
pub(crate) fn ref_arg(field: &str, value: &str) -> Result<(), ServiceError> {
    let refused = if value.is_empty() {
        "be empty"
    } else if value.starts_with('-') {
        "begin with '-'"
    } else {
        return Ok(());
    };
    Err(ServiceError::contract(format!(
        "gitrpc: {field} must not {refused}"
    )))
}

/// A repository id or a directory as git's records spell it: clean and composed.
pub(crate) fn nfc(path: &str) -> String {
    clean_nfc(path.as_bytes()).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_fields_are_named_in_order() {
        let message = |fields| require("stash.show", fields).unwrap_err().message;
        assert_eq!(
            message(&[("repoId", ""), ("sha", "a")]),
            "gitrpc: stash.show: repoId is required"
        );
        assert_eq!(
            message(&[("repoId", ""), ("sha", ""), ("branch", "")]),
            "gitrpc: stash.show: repoId, sha and branch are required"
        );
    }
}
