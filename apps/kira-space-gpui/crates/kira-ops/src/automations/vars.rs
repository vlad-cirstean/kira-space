//! The variables a command or prompt names.

/// What a run started from a task fills in.
pub(crate) const BUILTIN_VARS: [&str; 6] = ["task", "jira", "repo", "branch", "base", "worktree"];

/// Distinct `{name}` placeholders, in order of first use.
pub(crate) fn vars_used(text: &str) -> Vec<&str> {
    let mut seen = Vec::new();
    for (open, _) in text.match_indices('{') {
        let rest = &text[open + 1..];
        let Some(end) = rest.find(|c: char| !c.is_ascii_alphanumeric() && c != '_') else {
            continue;
        };
        let name = &rest[..end];
        let starts = name.chars().next().is_some_and(|c| !c.is_ascii_digit());
        if starts && rest[end..].starts_with('}') && !seen.contains(&name) {
            seen.push(name);
        }
    }
    seen
}

pub(crate) fn uses_task_vars(names: &[&str]) -> bool {
    names.iter().any(|name| BUILTIN_VARS.contains(name))
}
