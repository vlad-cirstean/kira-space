//! Pasted pull request, issue and branch links.

use crate::links::{Url, unescape};
use crate::{BranchLink, Repo};

use super::PRIMARY_HOST;

/// An owner or repository name.
pub(super) fn is_name(text: &str) -> bool {
    !text.is_empty()
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "_.-".contains(c))
}

pub(super) fn is_number(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit())
}

fn strip_ci<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let (head, rest) = text.split_at_checked(prefix.len())?;
    head.eq_ignore_ascii_case(prefix).then_some(rest)
}

/// Rewrites spellings with no scheme or with `www` and the short `owner/name#n`, which names an
/// issue (GitHub redirects a pull request).
pub(super) fn expand_link(text: &str) -> Option<String> {
    if let Some((repo, number)) = text.split_once('#')
        && let Some((owner, name)) = repo.split_once('/')
        && is_name(owner)
        && is_name(name)
        && is_number(number)
    {
        return Some(format!(
            "https://{PRIMARY_HOST}/{owner}/{name}/issues/{number}"
        ));
    }
    let rest = strip_ci(text, "https://")
        .or_else(|| strip_ci(text, "http://"))
        .unwrap_or(text);
    let rest = strip_ci(rest, "www.").unwrap_or(rest);
    let rest = strip_ci(rest, "github.com/")?;
    Some(format!("https://{PRIMARY_HOST}/{rest}"))
}

/// An `https` link and its `/owner/name/{pull|issues|tree}/...` path; the host is the caller's to
/// check. Query, fragment and one trailing slash are ignored.
pub(super) fn split_link(raw: &str) -> Option<BranchLink> {
    let url = Url::parse(raw.trim())?;
    if !url.https || url.authority.is_empty() {
        return None;
    }
    let path = url.path.strip_prefix('/').unwrap_or(url.path);
    let mut segments: Vec<String> = path.split('/').map(unescape).collect::<Option<_>>()?;
    if segments.last().is_some_and(String::is_empty) {
        segments.pop();
    }
    let [owner, name, kind, rest @ ..] = segments.as_slice() else {
        return None;
    };
    let name = name.strip_suffix(".git").unwrap_or(name);
    let first = rest.first()?;
    if !is_name(owner) || !is_name(name) {
        return None;
    }
    let mut link = BranchLink {
        repo: Repo {
            host: url.authority.to_owned(),
            owner: owner.clone(),
            name: name.to_owned(),
        },
        ..BranchLink::default()
    };
    match kind.as_str() {
        "pull" | "issues" => {
            let number: i64 = is_number(first).then(|| first.parse().ok()).flatten()?;
            if number <= 0 {
                return None;
            }
            if kind == "issues" {
                if rest.len() != 1 {
                    return None;
                }
                link.issue = true;
            } else if !valid_pull_tail(&rest[1..]) {
                return None;
            }
            link.number = number;
        }
        "tree" => {
            if rest.iter().any(String::is_empty) {
                return None;
            }
            link.tree_path = rest.join("/");
        }
        _ => return None,
    }
    Some(link)
}

/// Nothing, or a known tab, with sub paths only where the tab takes them.
fn valid_pull_tail(tail: &[String]) -> bool {
    let Some((tab, deeper)) = tail.split_first() else {
        return true;
    };
    let takes_sub_paths = match tab.as_str() {
        "files" | "commits" | "changes" => true,
        "checks" => false,
        _ => return false,
    };
    (takes_sub_paths || deeper.is_empty()) && !deeper.iter().any(String::is_empty)
}
