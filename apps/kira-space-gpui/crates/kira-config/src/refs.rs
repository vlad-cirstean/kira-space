//! `${NAME}` (environment variable) and `${secret:name}` (app secret) references in a string.

use std::sync::LazyLock;

use regex::Regex;

use crate::Problem;
use crate::problem::Message;

const SYNTAX: &str = "${NAME} or ${secret:name}";
pub(crate) const SECRET_SYNTAX: &str = "${secret:name}";

static ENV_NAME: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^[A-Za-z_][A-Za-z0-9_]*$").ok());
static SECRET_NAME: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^[a-z0-9][a-z0-9_.-]{0,63}$").ok());

fn matches(pattern: &Option<Regex>, text: &str) -> bool {
    pattern.as_ref().is_some_and(|p| p.is_match(text))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefKind {
    Env,
    Secret,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ref {
    pub kind: RefKind,
    pub name: String,
    /// Bytes of the whole reference.
    pub start: usize,
    pub end: usize,
}

/// The references in `text`. A malformed `${...}` is a problem naming its byte column, never the
/// content; the caller adds the line.
pub fn refs(text: &str) -> Result<Vec<Ref>, Problem> {
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(found) = text[from..].find('$') {
        let start = from + found;
        let rest = &text[start..];
        if rest.starts_with("$${") {
            from = start + 3;
            continue;
        }
        if !rest.starts_with("${") {
            from = start + 1;
            continue;
        }
        let bad = || {
            Message::RefInvalid {
                column: start + 1,
                syntax: SYNTAX,
            }
            .problem()
        };
        let close = rest[2..].find(['}', '$']).ok_or_else(bad)?;
        if rest.as_bytes()[2 + close] == b'$' {
            return Err(bad());
        }
        let body = &rest[2..2 + close];
        let (kind, name) = match body.strip_prefix("secret:") {
            Some(name) if matches(&SECRET_NAME, name) => (RefKind::Secret, name),
            _ if matches(&ENV_NAME, body) => (RefKind::Env, body),
            _ => return Err(bad()),
        };
        let end = start + 2 + close + 1;
        out.push(Ref {
            kind,
            name: name.to_owned(),
            start,
            end,
        });
        from = end;
    }
    Ok(out)
}

/// Whether `text` is exactly one secret reference.
pub(crate) fn whole_secret(text: &str) -> bool {
    matches!(refs(text).as_deref(), Ok([only])
        if only.kind == RefKind::Secret && only.start == 0 && only.end == text.len())
}

#[cfg(test)]
mod tests;
