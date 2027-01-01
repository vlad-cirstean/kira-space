//! The variables a script names: `{name}` in a prompt, `$KIRA_…` in a command.

use std::ops::Range;

/// What a run started from a task fills in.
pub const BUILTIN_VARS: [&str; 6] = ["task", "jira", "repo", "branch", "base", "worktree"];

pub const PARAM_ENV_PREFIX: &str = "KIRA_PARAM_";
pub const BUILTIN_ENV_PREFIX: &str = "KIRA_";

pub fn is_ident(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// Each `{…}` of `text` holding name characters only, with its bytes and its name. The name may be
/// empty or start with a digit: the caller says what counts.
pub fn places(text: &str) -> impl Iterator<Item = (Range<usize>, &str)> {
    text.match_indices('{').filter_map(move |(at, _)| {
        let rest = &text[at + 1..];
        let end = rest.find(|c: char| !is_ident(c))?;
        rest[end..]
            .starts_with('}')
            .then(|| (at..at + end + 2, &rest[..end]))
    })
}

/// Distinct `{name}` placeholders, in order of first use.
pub fn vars_used(text: &str) -> Vec<&str> {
    let mut seen = Vec::new();
    for (_, name) in places(text) {
        let starts = name.chars().next().is_some_and(|c| !c.is_ascii_digit());
        if starts && !seen.contains(&name) {
            seen.push(name);
        }
    }
    seen
}

pub fn uses_task_vars(names: &[&str]) -> bool {
    names.iter().any(|name| BUILTIN_VARS.contains(name))
}

/// The environment name a command reads the parameter `name` from.
pub fn param_env(name: &str) -> String {
    format!("{PARAM_ENV_PREFIX}{}", name.to_uppercase())
}

/// The environment name a command reads a task variable from.
pub fn builtin_env(name: &str) -> String {
    format!("{BUILTIN_ENV_PREFIX}{}", name.to_uppercase())
}
