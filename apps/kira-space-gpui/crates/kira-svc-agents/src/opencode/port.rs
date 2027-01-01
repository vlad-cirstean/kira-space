//! Moves settings between the CLI's config and `settings.yaml`: references, servers and
//! permissions.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use kira_config::{RefKind, refs};
use regex::Regex;
use serde::Deserialize;
use serde::de::IgnoredAny;

use crate::error::AgentError;
use crate::opencode::facts::SUBSTITUTION_MARKS;
use crate::opencode::rules::RuleSet;
use crate::opencode::settings;
use crate::sandbox::edit_entry;

pub use crate::opencode::servers::mcp_doc;

static ENV_REF: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"\{env:([A-Za-z_][A-Za-z0-9_]*)\}").ok());

pub fn env_ref(name: &str) -> String {
    format!("{{env:{name}}}")
}

fn marked(text: &str) -> bool {
    SUBSTITUTION_MARKS.iter().any(|mark| text.contains(mark))
}

/// A config string as `settings.yaml` text: `{env:NAME}` to `${NAME}`, a literal `${` to `$${`.
/// `None` for `{file:...}`.
pub fn refs_to_kira(text: &str) -> Option<String> {
    if text.contains("{file:") {
        return None;
    }
    let text = text.replace("${", "$${");
    let pattern = ENV_REF.as_ref()?;
    Some(pattern.replace_all(&text, "$${$1}").into_owned())
}

/// The inverse of [`refs_to_kira`]; `${secret:x}` names the variable `secret_env(x)`. `None` where
/// the CLI would misread a `$${` escape or a literal mark.
pub fn refs_from_kira(text: &str, secret_env: &dyn Fn(&str) -> String) -> Option<String> {
    if text.contains("$${") {
        return None;
    }
    let mut out = String::new();
    let mut last = 0;
    for found in refs(text).ok()? {
        let literal = &text[last..found.start];
        if marked(literal) {
            return None;
        }
        out.push_str(literal);
        out.push_str(&env_ref(&match found.kind {
            RefKind::Secret => secret_env(&found.name),
            RefKind::Env => found.name,
        }));
        last = found.end;
    }
    let rest = &text[last..];
    if marked(rest) {
        return None;
    }
    out.push_str(rest);
    Some(out)
}

fn encode(rules: &RuleSet) -> Result<String, AgentError> {
    serde_json::to_string(rules)
        .map_err(|error| AgentError::failed(format!("opencode: encode permission: {error}")))
}

fn decode(text: &str) -> Result<RuleSet, AgentError> {
    serde_json::from_str(text)
        .map_err(|error| AgentError::failed(format!("opencode: permission rule: {error}")))
}

/// The `permission` document by key, each value as JSON text in rule order, and the notes. As at
/// launch, an allow the CLI cannot take is a note and such a deny an error.
pub fn permission_doc(
    allow: &[String],
    deny: &[String],
) -> Result<(BTreeMap<String, String>, Vec<String>), AgentError> {
    let (rules, notes) = settings::permissions(allow, deny)?;
    let mut doc = BTreeMap::new();
    for (key, set) in rules {
        doc.insert(key, encode(&set)?);
    }
    Ok((doc, notes))
}

/// Puts the allows of `add` after the user's `*` entry and its other rules last, so the user's
/// asks and denies win. The second value lists the allows a user deny covers.
pub fn merge_permission(existing: &str, add: &str) -> Result<(String, Vec<String>), AgentError> {
    let mut merged = decode(existing)?;
    let shadowed = merged.merge_under_user(decode(add)?);
    Ok((encode(&merged)?, shadowed))
}

/// A `permission` document read as allow and deny entries in Kira's tool names.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct KiraPermissions {
    pub allow: Vec<String>,
    pub deny: Vec<String>,
    /// Keys and patterns with no Kira form.
    pub skipped: Vec<String>,
    /// Keys that both allow and deny, where the deny wins.
    pub mixed: Vec<String>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Entry {
    Rules(RuleSet),
    Other(IgnoredAny),
}

fn kira_tool(key: &str) -> Option<&'static str> {
    Some(match key {
        "read" => "Read",
        "glob" => "Glob",
        "grep" => "Grep",
        "edit" => "Edit",
        "write" => "Write",
        "bash" => "Bash",
        "webfetch" => "WebFetch",
        "websearch" => "WebSearch",
        "todowrite" => "TodoWrite",
        "task" => "Task",
        "skill" => "Skill",
        _ => return None,
    })
}

fn kira_entry(key: &str, pattern: &str) -> Option<String> {
    if pattern == "*"
        && let Some(server) = key.strip_suffix("_*").filter(|server| !server.is_empty())
    {
        return Some(format!("mcp__{server}"));
    }
    let name = kira_tool(key)?;
    match (pattern, key) {
        ("*", _) => Some(name.to_owned()),
        (_, "bash") => Some(match pattern.strip_suffix('*') {
            Some(prefix) => format!("Bash({prefix}:*)"),
            None => format!("Bash({pattern})"),
        }),
        (_, "edit") => Some(edit_entry(pattern)),
        _ => None,
    }
}

pub fn kira_permissions(raw: &str) -> KiraPermissions {
    let mut out = KiraPermissions::default();
    let Ok(keys) = serde_json::from_str::<Option<BTreeMap<String, Entry>>>(raw) else {
        out.skipped.push("permission".to_owned());
        return out;
    };
    for (key, entry) in keys.unwrap_or_default() {
        let Entry::Rules(rules) = entry else {
            out.skipped.push(format!("permission.{key}"));
            continue;
        };
        let (allows, denies) = (out.allow.len(), out.deny.len());
        for (pattern, action) in rules.iter() {
            match (kira_entry(&key, pattern), action) {
                (Some(name), "allow") => out.allow.push(name),
                (Some(name), "deny") => out.deny.push(name),
                _ => out.skipped.push(format!("permission.{key}.{pattern}")),
            }
        }
        if out.allow.len() > allows && out.deny.len() > denies {
            out.mixed.push(key);
        }
    }
    out
}
