//! Rules for the repository's address and branch.

use std::sync::LazyLock;

use kira_git_porcelain::remote::parse_url;
use regex::Regex;

static SCP_LIKE: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^[A-Za-z0-9._-]+@[A-Za-z0-9.-]+:[^\s]+$").ok());
static BRANCH: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^[A-Za-z0-9][A-Za-z0-9._/-]{0,199}$").ok());

fn matches(pattern: &Option<Regex>, text: &str) -> bool {
    pattern.as_ref().is_some_and(|p| p.is_match(text))
}

/// Accepts https, ssh, scp-like and file addresses, refusing userinfo that could hold a
/// credential: any on https and file, a password on ssh.
pub fn valid_repo_url(raw: &str) -> bool {
    if raw.is_empty() || raw.contains([' ', '\t', '\r', '\n', '\0']) || raw.starts_with('-') {
        return false;
    }
    if !raw.contains("://") {
        return matches(&SCP_LIKE, raw);
    }
    let Some(url) = parse_url(raw) else {
        return false;
    };
    match url.scheme.to_ascii_lowercase().as_str() {
        "https" => url.userinfo.is_none() && !url.host.is_empty(),
        "ssh" => !url.host.is_empty() && url.userinfo.is_none_or(|user| !user.contains(':')),
        "file" => url.userinfo.is_none() && url.path.starts_with('/'),
        _ => false,
    }
}

/// A plain branch name, stricter than git, so that it never reads as an option.
pub fn valid_branch(branch: &str) -> bool {
    matches(&BRANCH, branch)
        && !branch.contains("..")
        && !branch.contains("//")
        && ![".lock", "/", "."].iter().any(|end| branch.ends_with(end))
}
