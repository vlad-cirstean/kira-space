//! Azure DevOps remote forms and organization addresses.

use crate::Repo;
use crate::links::{Url, path_escape, unescape};

/// The one host every Azure Repos repository normalizes to.
pub const HOST: &str = "dev.azure.com";

const LEGACY_SUFFIX: &str = ".visualstudio.com";

/// Reads
/// - `https://[org@]dev.azure.com/{org}/{project}/_git/{repo}`
/// - `https://{org}.visualstudio.com/[{collection}/]{project}/_git/{repo}`
/// - `{user}@ssh.dev.azure.com:v3/{org}/{project}/{repo}`
/// - `{org}@vs-ssh.visualstudio.com:v3/{org}/{project}/{repo}`
/// - `ssh://[user@]host[:22]/v3/{org}/{project}/{repo}` and the legacy `.../{project}/_ssh/{repo}`
///
/// A remote with no project segment is refused.
pub(super) fn parse_remote(raw: &str) -> Option<Repo> {
    let raw = raw.trim();
    if raw.is_empty()
        || raw
            .chars()
            .any(|c| c == ' ' || c == '\\' || c.is_ascii_control())
    {
        return None;
    }
    if raw.starts_with("https://") {
        parse_https(raw)
    } else if let Some(rest) = raw.strip_prefix("ssh://") {
        parse_ssh_url(rest)
    } else if raw.contains("://") {
        None
    } else {
        parse_scp(raw)
    }
}

/// The unescaped segments of `path`; an empty, control bearing or slash bearing one fails.
pub(super) fn segments(path: &str) -> Option<Vec<String>> {
    let path = path.trim_matches('/');
    if path.is_empty() {
        return None;
    }
    path.split('/')
        .map(|part| {
            unescape(part).filter(|s| {
                !s.is_empty() && !s.contains('/') && !s.chars().any(|c| c.is_ascii_control())
            })
        })
        .collect()
}

fn repo(org: &str, project: &str, name: &str) -> Option<Repo> {
    let name = name.strip_suffix(".git").unwrap_or(name);
    let ok = !org.is_empty() && !project.is_empty() && !name.is_empty();
    ok.then(|| Repo {
        host: HOST.into(),
        owner: format!("{org}/{project}"),
        name: name.to_owned(),
    })
}

/// The organization of a `{org}.visualstudio.com` host.
pub(super) fn legacy_org(host: &str) -> Option<String> {
    let host = host.to_lowercase();
    let org = host.strip_suffix(LEGACY_SUFFIX)?;
    (!org.is_empty() && !org.contains('.')).then(|| org.to_owned())
}

fn parse_https(raw: &str) -> Option<Repo> {
    let url = Url::parse(raw)?;
    let fragment = raw.split_once('#').is_some_and(|(_, f)| !f.is_empty());
    if url.authority.is_empty() || !url.query.is_empty() || fragment {
        return None;
    }
    if !matches!(url.port(), "" | "443") {
        return None;
    }
    let parts = segments(url.path)?;
    let parts: Vec<&str> = parts.iter().map(String::as_str).collect();
    let host = url.hostname().to_lowercase();
    if host == HOST {
        let [org, project, "_git", name] = parts[..] else {
            return None;
        };
        if url.user.is_some() && url.username()?.to_lowercase() != org.to_lowercase() {
            return None;
        }
        return repo(org, project, name);
    }
    let org = legacy_org(&host)?;
    match parts[..] {
        [project, "_git", name] | [_, project, "_git", name] => repo(&org, project, name),
        _ => None,
    }
}

fn ssh_host(host: &str) -> bool {
    host.eq_ignore_ascii_case("ssh.dev.azure.com")
        || host.eq_ignore_ascii_case("vs-ssh.visualstudio.com")
}

fn ssh_v3(path: &str) -> Option<Repo> {
    let parts = segments(path)?;
    match &parts[..] {
        [v3, org, project, name] if v3 == "v3" => repo(org, project, name),
        _ => None,
    }
}

/// `{user}@host:v3/{org}/{project}/{repo}`.
fn parse_scp(raw: &str) -> Option<Repo> {
    let (_, rest) = raw.rsplit_once('@')?;
    let (host, path) = rest.split_once(':')?;
    if !ssh_host(host) {
        return None;
    }
    ssh_v3(path)
}

fn parse_ssh_url(rest: &str) -> Option<Repo> {
    let (authority, path) = rest.split_once('/')?;
    let authority = authority
        .rsplit_once('@')
        .map_or(authority, |(_, host)| host);
    let (host, port) = match authority.split_once(':') {
        Some((host, port)) => (host, Some(port)),
        None => (authority, None),
    };
    if port.is_some_and(|p| p != "22") {
        return None;
    }
    if ssh_host(host) {
        return ssh_v3(path);
    }
    let org = legacy_org(host)?;
    let parts = segments(path)?;
    let parts: Vec<&str> = parts.iter().map(String::as_str).collect();
    match parts[..] {
        [project, "_ssh", name] | [_, project, "_ssh", name] => repo(&org, project, name),
        _ => None,
    }
}

/// The organization and project of `repo.owner`.
pub(super) fn split(repo: &Repo) -> Option<(&str, &str)> {
    let (org, project) = repo.owner.split_once('/')?;
    (!org.is_empty() && !project.is_empty() && !repo.name.is_empty()).then_some((org, project))
}

/// The organization URL `az --org` takes.
pub(super) fn org_url(org: &str) -> String {
    format!("https://{HOST}/{}", path_escape(org))
}

/// The canonical form of an organization URL from `az devops configure`.
pub(super) fn normalize_org_url(raw: &str) -> Option<String> {
    let url = Url::parse(raw.trim()).filter(|u| u.https)?;
    let host = url.hostname().to_lowercase();
    if host == HOST {
        return match &segments(url.path)?[..] {
            [org] => Some(org_url(org)),
            _ => None,
        };
    }
    legacy_org(&host).map(|org| org_url(&org))
}
