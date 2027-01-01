//! Remote URL forms of GitHub and GitHub Enterprise.

use crate::Repo;

/// `https`, `http`, `ssh`, `git` URLs and `git@host:owner/repo(.git)`; only two path segments.
pub(super) fn parse_remote(url: &str) -> Option<Repo> {
    let url = url.trim();
    if let Some(rest) = ["https://", "http://", "git://"]
        .iter()
        .find_map(|scheme| url.strip_prefix(scheme))
    {
        let rest = cut(cut(rest, '?'), '#');
        let (host, path) = rest.split_once('/')?;
        return finish(without_user(host), path);
    }
    if let Some(rest) = url.strip_prefix("ssh://") {
        let (authority, path) = cut(rest, '?').split_once('/')?;
        return finish(cut(without_user(authority), ':'), path);
    }
    let text = without_user(cut(cut(url, '?'), '#'));
    let (host, path) = text.split_once(':')?;
    if host.contains('/') {
        return None;
    }
    finish(host, path)
}

fn cut(text: &str, at: char) -> &str {
    text.split_once(at).map_or(text, |(before, _)| before)
}

fn without_user(text: &str) -> &str {
    text.rsplit_once('@').map_or(text, |(_, rest)| rest)
}

fn finish(host: &str, path: &str) -> Option<Repo> {
    let (owner, name) = path.trim_matches('/').split_once('/')?;
    let name = name.strip_suffix(".git").unwrap_or(name);
    let ok = !host.is_empty() && !owner.is_empty() && !name.is_empty() && !name.contains('/');
    ok.then(|| Repo {
        host: host.to_lowercase(),
        owner: owner.to_owned(),
        name: name.to_owned(),
    })
}
