//! Whether a name or a value looks like a credential, as Go's `internal/credshape`.

use std::sync::LazyLock;

use regex::Regex;

const SECRET_NAME_PARTS: [&str; 11] = [
    "token",
    "secret",
    "passw",
    "pwd",
    "apikey",
    "api_key",
    "auth",
    "credential",
    "bearer",
    "private",
    "cookie",
];
const SECRET_NAME_ENDS: [&str; 2] = ["_pat", "_key"];
const VALUE_PREFIXES: [&str; 7] = [
    "sk-",
    "ghp_",
    "gho_",
    "github_pat_",
    "glpat-",
    "AKIA",
    "AIza",
];

/// A Slack token, a JWT or a long hex run, each alone.
static SHAPES: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"^xox[abp]-|^eyJ[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+\.[A-Za-z0-9_-]*$|^[0-9a-fA-F]{32,}$")
        .ok()
});
static BASE64: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new("^[A-Za-z0-9_-]{32,}$").ok());

fn is_match(pattern: &LazyLock<Option<Regex>>, text: &str) -> bool {
    pattern.as_ref().is_some_and(|p| p.is_match(text))
}

/// Whether a variable, flag or query parameter name marks a credential.
pub fn name(name: &str) -> bool {
    let name = name.to_lowercase().replace('-', "_");
    SECRET_NAME_PARTS.iter().any(|part| name.contains(part))
        || SECRET_NAME_ENDS.iter().any(|end| name.ends_with(end))
}

/// Whether `value` looks like a credential alone: a known prefix, a JWT, or a long hex or
/// mixed-case base64url run.
pub fn value(value: &str) -> bool {
    VALUE_PREFIXES
        .iter()
        .any(|prefix| value.len() > prefix.len() && value.starts_with(prefix))
        || is_match(&SHAPES, value)
        || (is_match(&BASE64, value)
            && value.bytes().any(|b| b.is_ascii_uppercase())
            && value.bytes().any(|b| b.is_ascii_lowercase())
            && value.bytes().any(|b| b.is_ascii_digit()))
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_value_rule() {
        let long = "a1B2".repeat(8);
        let cases: &[(&str, bool)] = &[
            ("sk-1", true),
            ("sk-", false),
            ("ghp_x", true),
            ("gho_x", true),
            ("github_pat_x", true),
            ("glpat-x", true),
            ("AKIAX", true),
            ("AIzax", true),
            ("xoxb-1", true),
            ("xoxz-1", false),
            ("eyJa.b.", true),
            ("eyJa.b", false),
            ("0123456789abcdefABCDEF0123456789", true),
            ("0123456789abcdef0123456789abcde", false),
            (&long, true),
            (&long[1..], false),
            ("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa_-B", false),
            ("plain words with spaces and Caps 1", false),
        ];
        for (value, want) in cases {
            assert_eq!(super::value(value), *want, "{value}");
        }
    }
}
