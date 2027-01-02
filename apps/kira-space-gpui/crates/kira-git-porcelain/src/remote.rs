//! A git remote address as a stable repository key. Keys are stored, so they follow Go's `net/url`
//! exactly: a URL library that cleans `..`, keeps percent signs or rewrites hosts gives other keys.

use percent_encoding::percent_decode_str;

use crate::path::wire_text;

/// The lowercase `host/path` of `raw`, without scheme, user, password, port or `.git`; `None` when
/// `raw` names no hosted repository.
pub fn key(raw: &str) -> Option<String> {
    let raw = raw.trim();
    if raw.is_empty() || raw.contains(char::is_whitespace) {
        return None;
    }
    let (host, path) = if raw.contains("://") {
        url_form(raw)?
    } else {
        scp_form(raw)?
    };
    let host = lower(&host);
    let path = path.trim_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path);
    let path = lower(path.trim_matches('/'));
    if host.is_empty() || path.is_empty() || host.contains(['/', '@', ':']) {
        return None;
    }
    if path
        .split('/')
        .any(|segment| matches!(segment, "" | "." | ".."))
    {
        return None;
    }
    Some(format!("{host}/{path}"))
}

/// One rune to one rune, as Go lowers.
fn lower(text: &str) -> String {
    text.chars()
        .map(|c| c.to_lowercase().next().unwrap_or(c))
        .collect()
}

/// `[user@]host:path`. A leading slash, dot or tilde means a file system path.
fn scp_form(raw: &str) -> Option<(String, String)> {
    if raw.starts_with(['/', '.', '~']) || raw.contains('\\') {
        return None;
    }
    let (host, path) = raw.split_once(':')?;
    // A drive letter (`C:/work/repo`) is a local path, not a host.
    if host.is_empty() || (host.len() == 1 && path.len() > 1 && path.starts_with('/')) {
        return None;
    }
    let host = host.rsplit_once('@').map_or(host, |(_, host)| host);
    Some((host.to_owned(), path.to_owned()))
}

/// A URL with an authority, split by the rules of Go's `net/url`.
#[derive(Debug)]
pub struct Url<'a> {
    /// As written; empty for `//host/path`.
    pub scheme: &'a str,
    /// What stands before the last `@`, still escaped; `Some` even when empty.
    pub userinfo: Option<&'a str>,
    /// What follows the userinfo, as written: the host and its port.
    pub authority: &'a str,
    /// Without its port, decoded.
    pub host: String,
    /// As written, with its leading `/` when present.
    pub raw_path: &'a str,
    /// Decoded.
    pub path: String,
    /// As written, without its `?`; Go checks nothing in it.
    pub query: &'a str,
}

/// `None` for text Go's parser refuses and for a URL without `//`.
pub fn parse_url(raw: &str) -> Option<Url<'_>> {
    let (rest, fragment) = raw.split_once('#').unwrap_or((raw, ""));
    if rest.bytes().any(|b| b.is_ascii_control()) {
        return None;
    }
    let (scheme, rest) = split_scheme(rest)?;
    let (rest, query) = rest.split_once('?').unwrap_or((rest, ""));
    // Without `//` there is no host, and `///` after no scheme is a path.
    if scheme.is_empty() && rest.starts_with("///") {
        return None;
    }
    let rest = rest.strip_prefix("//")?;
    let (authority, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
    let (userinfo, host) = match authority.rsplit_once('@') {
        Some((user, host)) => {
            if !user.bytes().all(userinfo_byte) || !escapes_valid(user) {
                return None;
            }
            (Some(user), host)
        }
        None => (None, authority),
    };
    if !escapes_valid(path) || !escapes_valid(fragment) {
        return None;
    }
    Some(Url {
        scheme,
        userinfo,
        authority: host,
        host: host_name(host)?,
        raw_path: path,
        path: decoded(path),
        query,
    })
}

fn url_form(raw: &str) -> Option<(String, String)> {
    let url = parse_url(raw)?;
    (!url.scheme.eq_ignore_ascii_case("file")).then_some((url.host, url.path))
}

/// An empty scheme is a URL without one; `None` is a leading colon.
fn split_scheme(url: &str) -> Option<(&str, &str)> {
    for (at, byte) in url.bytes().enumerate() {
        match byte {
            b'a'..=b'z' | b'A'..=b'Z' => {}
            b'0'..=b'9' | b'+' | b'-' | b'.' if at > 0 => {}
            b':' if at == 0 => return None,
            b':' => return Some((&url[..at], &url[at + 1..])),
            _ => break,
        }
    }
    Some(("", url))
}

fn userinfo_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || b"-._:~!$&'()*+,;=%@".contains(&byte)
}

/// The host without its port. A bracketed IPv6 address keeps its colons, so [`key`] refuses it.
fn host_name(host: &str) -> Option<String> {
    if let Some(inner) = host.strip_prefix('[') {
        let (address, port) = inner.split_once(']')?;
        let port_ok = port.is_empty()
            || port
                .strip_prefix(':')
                .is_some_and(|p| p.bytes().all(|b| b.is_ascii_digit()));
        let address_ok = address
            .bytes()
            .all(|b| b.is_ascii_hexdigit() || b":.%".contains(&b));
        return (port_ok && address_ok).then(|| format!("[{address}]"));
    }
    let name = match host.rfind(':') {
        Some(at) if host[at + 1..].bytes().all(|b| b.is_ascii_digit()) => &host[..at],
        Some(_) => return None,
        None => host,
    };
    let allowed = |b: u8| {
        !b.is_ascii() || b.is_ascii_alphanumeric() || b"-._~!$&'()*+,;=:<>]\"%".contains(&b)
    };
    // A host escapes non-ASCII bytes only.
    let escapes_high = name.split('%').skip(1).all(|tail| {
        matches!(
            tail.as_bytes().first(),
            Some(b'8' | b'9' | b'a'..=b'f' | b'A'..=b'F')
        )
    });
    (name.bytes().all(allowed) && escapes_valid(name) && escapes_high).then(|| decoded(name))
}

fn escapes_valid(text: &str) -> bool {
    text.split('%').skip(1).all(|tail| {
        tail.as_bytes()
            .get(..2)
            .is_some_and(|pair| pair.iter().all(u8::is_ascii_hexdigit))
    })
}

fn decoded(text: &str) -> String {
    wire_text(&percent_decode_str(text).collect::<Vec<u8>>())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_matches_go() {
        let cases = [
            (
                "https://github.com/KiraTheCat/Kira-Studio.git",
                Some("github.com/kirathecat/kira-studio"),
            ),
            (
                "http://github.com/acme/billing",
                Some("github.com/acme/billing"),
            ),
            (
                "ssh://git@github.com:22/acme/billing.git",
                Some("github.com/acme/billing"),
            ),
            (
                "git@github.com:acme/billing.git",
                Some("github.com/acme/billing"),
            ),
            ("github.com:acme/billing", Some("github.com/acme/billing")),
            (
                "git://example.org/acme/billing.git",
                Some("example.org/acme/billing"),
            ),
            (
                "https://github.com/acme/billing/",
                Some("github.com/acme/billing"),
            ),
            (
                "https://GitHub.COM/acme/billing",
                Some("github.com/acme/billing"),
            ),
            (
                "https://gitlab.com/group/sub/deep/repo.git",
                Some("gitlab.com/group/sub/deep/repo"),
            ),
            (
                "https://oauth2:not-a-token@github.com/acme/billing.git",
                Some("github.com/acme/billing"),
            ),
            (
                "https://user:pw@host.example:8443/a/b",
                Some("host.example/a/b"),
            ),
            // Percent signs decode, dot segments stay and are refused, any digit port is taken.
            ("https://github.com/acme/a%20b", Some("github.com/acme/a b")),
            ("https://github.com/acme/%2e%2e/billing", None),
            ("https://github.com/acme/%zz", None),
            ("ssh://git@host.example:99999/a/b", Some("host.example/a/b")),
            ("ssh://git@host.example:x/a/b", None),
            ("git@host.example:a/%41", Some("host.example/a/%41")),
            ("/srv/git/billing.git", None),
            ("./billing", None),
            ("file:///srv/git/billing.git", None),
            ("~/billing", None),
            ("C:/work/repo", None),
            (r"C:\work\repo", None),
            ("https://github.com", None),
            ("https://github.com/", None),
            ("https://github.com/a/../b", None),
            ("not a url", None),
            ("", None),
            ("billing", None),
        ];
        for (raw, want) in cases {
            assert_eq!(key(raw).as_deref(), want, "{raw:?}");
        }
    }
}
