//! Web addresses of Azure Repos, both ways.

use super::remote::{HOST, legacy_org, org_url, segments, split};
use crate::Repo;
use crate::links::{Url, path_escape};

/// The repository's page; the host's front page for a repository that is none of Azure's.
pub(super) fn repo_web_url(repo: &Repo) -> String {
    match split(repo) {
        Some((org, project)) => format!(
            "{}/{}/_git/{}",
            org_url(org),
            path_escape(project),
            path_escape(&repo.name)
        ),
        None => format!("https://{HOST}"),
    }
}

/// Whether the browser may open `url` as a pull request.
pub(super) fn is_pull_request_url(url: &Url<'_>) -> bool {
    let parts: Vec<&str> = url.path.split('/').collect();
    url.https
        && url.user.is_none()
        && url.authority == HOST
        && matches!(parts.as_slice(), ["", org, project, "_git", name, "pullrequest", number]
            if !org.is_empty() && !project.is_empty() && !name.is_empty()
                && positive(number).is_some())
}

fn positive(text: &str) -> Option<i64> {
    if !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse().ok().filter(|&n| n > 0)
}

/// What a web link names.
pub(super) enum Target {
    PullRequest(i64),
    WorkItem(i64),
    Branch(String),
}

/// `dev.azure.com/{org}/{project}/{_git/{repo}|_workitems}/...` and the `{org}.visualstudio.com`
/// form, which may carry a collection segment. A `path` query names a file and is ignored. The
/// repository's name is empty for a work item.
pub(super) fn parse_web(raw: &str) -> Option<(Repo, Target)> {
    let url = Url::parse(raw.trim())?;
    if !url.https || url.user.is_some() || !url.port().is_empty() {
        return None;
    }
    let mut parts = segments(url.path)?;
    let host = url.hostname().to_lowercase();
    let org = if host == HOST {
        parts.remove(0)
    } else {
        let org = legacy_org(&host)?;
        if parts.len() > 2 && matches!(parts[2].as_str(), "_git" | "_workitems") {
            parts.remove(0);
        }
        org
    };
    let [project, marker, rest @ ..] = parts.as_slice() else {
        return None;
    };
    let mut repo = Repo {
        host: HOST.into(),
        owner: format!("{org}/{project}"),
        name: String::new(),
    };
    let target = match marker.as_str() {
        "_git" => {
            let [name, rest @ ..] = rest else {
                return None;
            };
            repo.name = name.strip_suffix(".git").unwrap_or(name).to_owned();
            match rest {
                [kind, number] if kind == "pullrequest" => Target::PullRequest(positive(number)?),
                [] => {
                    let version = url.query_value("version")?;
                    let branch = version.strip_prefix("GB").filter(|b| !b.is_empty())?;
                    Target::Branch(branch.to_owned())
                }
                _ => return None,
            }
        }
        "_workitems" => match rest {
            [kind, number] if kind == "edit" => Target::WorkItem(positive(number)?),
            _ => return None,
        },
        _ => return None,
    };
    Some((repo, target))
}
