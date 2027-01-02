//! Names an import and an export share: the variable a secret travels as, a secret's name, and
//! Claude's form of a reference.

use kira_config::{RefKind, refs};

const SECRET_ENV_PREFIX: &str = "KIRA_SECRET_";
const MAX_NAME: usize = 56;

/// The variable `${secret:name}` is exported as. Two names can give one variable.
pub fn secret_env_name(name: &str) -> String {
    let tail = name.to_uppercase();
    let tail = tail.bytes().map(|byte| {
        if byte.is_ascii_uppercase() || byte.is_ascii_digit() {
            char::from(byte)
        } else {
            '_'
        }
    });
    SECRET_ENV_PREFIX.chars().chain(tail).collect()
}

/// `text` as a secret's name, short enough for a `-2` after it.
pub fn sanitize(text: &str) -> String {
    let mapped: String = text
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'a'..='z' | '0'..='9' | '_' | '.' | '-' => c,
            _ => '-',
        })
        .collect();
    let name: String = mapped
        .trim_start_matches(['-', '_', '.'])
        .chars()
        .take(MAX_NAME)
        .collect();
    if name.is_empty() {
        "secret".to_owned()
    } else {
        name
    }
}

/// Settings text as Claude config text: `${secret:x}` becomes `${KIRA_SECRET_X}`, through
/// `secret_env`. `None` for a malformed reference or a `$${` escape, which Claude cannot write.
pub fn to_claude_refs(text: &str, secret_env: &dyn Fn(&str) -> String) -> Option<String> {
    if text.contains("$${") {
        return None;
    }
    let found = refs(text).ok()?;
    let mut out = String::new();
    let mut last = 0;
    for found in found {
        out.push_str(&text[last..found.start]);
        let name = match found.kind {
            RefKind::Secret => secret_env(&found.name),
            RefKind::Env => found.name,
        };
        out.push_str("${");
        out.push_str(&name);
        out.push('}');
        last = found.end;
    }
    out.push_str(&text[last..]);
    Some(out)
}

/// The way back: `${KIRA_SECRET_X}` becomes `${secret:x}` where a name of `saved` gives that
/// variable, the first one that does. Malformed text stays as it is.
pub fn from_claude_refs(text: &str, saved: &[&str]) -> String {
    let mut out = text.to_owned();
    let Ok(found) = refs(text) else {
        return out;
    };
    for found in found.into_iter().rev() {
        if found.kind != RefKind::Env || !found.name.starts_with(SECRET_ENV_PREFIX) {
            continue;
        }
        if let Some(name) = saved
            .iter()
            .find(|name| secret_env_name(name) == found.name)
        {
            out.replace_range(found.start..found.end, &format!("${{secret:{name}}}"));
        }
    }
    out
}
