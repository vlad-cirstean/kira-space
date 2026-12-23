//! Diagnostics of the app. The backend has no call that takes a log line, so a line goes to
//! stderr as `[scope] message`, where the terminal and the backend's own output show it. One place
//! writes it, so a later sink changes here only.

use std::fmt::Display;

pub fn warn(scope: &str, message: &str, cause: Option<&dyn Display>) {
    eprintln!("{}", line("warn", scope, message, cause));
}

pub fn error(scope: &str, message: &str, cause: Option<&dyn Display>) {
    eprintln!("{}", line("error", scope, message, cause));
}

fn line(level: &str, scope: &str, message: &str, cause: Option<&dyn Display>) -> String {
    match cause {
        Some(cause) => format!("{level} [{scope}] {message}: {cause}"),
        None => format!("{level} [{scope}] {message}"),
    }
}

#[cfg(test)]
mod tests {
    use super::line;

    #[test]
    fn line_names_level_scope_and_cause() {
        assert_eq!(
            line("warn", "tabs", "save failed", None),
            "warn [tabs] save failed"
        );
        assert_eq!(
            line("error", "tabs", "save failed", Some(&"disk full")),
            "error [tabs] save failed: disk full"
        );
    }
}
