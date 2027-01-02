//! Addresses of remotes and links. The path stays as written until it is split: a WHATWG parser
//! (`url`) folds `..`, ports and host names, so other links would match than the ones Go matched.

use kira_git_porcelain::remote::parse_url;
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, percent_decode_str, utf8_percent_encode};

/// Go's `url.PathEscape` of one segment.
const SEGMENT: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'~')
    .remove(b'$')
    .remove(b'&')
    .remove(b'+')
    .remove(b'=')
    .remove(b':')
    .remove(b'@');

pub fn path_escape(segment: &str) -> String {
    utf8_percent_encode(segment, SEGMENT).to_string()
}

/// A branch name in a URL path: each segment escaped, the separators kept.
pub fn ref_path(branch: &str) -> String {
    branch
        .split('/')
        .map(path_escape)
        .collect::<Vec<_>>()
        .join("/")
}

/// `None` on a broken escape or a result that is not UTF-8.
pub fn unescape(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    for (at, _) in text.match_indices('%') {
        let hex = bytes.get(at + 1..at + 3)?;
        if !hex.iter().all(u8::is_ascii_hexdigit) {
            return None;
        }
    }
    percent_decode_str(text).decode_utf8().ok().map(Into::into)
}

/// An absolute URL with an authority, every part as written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Url<'a> {
    /// Lower case in a parsed one.
    pub https: bool,
    pub scheme: &'a str,
    /// The userinfo before `@`.
    pub user: Option<&'a str>,
    /// With a port, if one was written.
    pub authority: &'a str,
    /// Escaped, with its leading `/` when present.
    pub path: &'a str,
    pub query: &'a str,
}

impl<'a> Url<'a> {
    /// Refuses what Go's parser refuses and everything a browser could read as another host. A
    /// space passes in the path and the query only, as Go's parser takes it there.
    pub fn parse(raw: &'a str) -> Option<Self> {
        if raw.chars().any(|c| c.is_control() || c == '\\') {
            return None;
        }
        let url = parse_url(raw)?;
        let host_ok = url.authority.chars().all(|c| {
            !c.is_ascii() || c.is_ascii_alphanumeric() || "-._~!$&'()*+,;=:[]".contains(c)
        });
        if url.scheme.is_empty() || !host_ok || unescape(url.raw_path).is_none() {
            return None;
        }
        Some(Self {
            https: url.scheme.eq_ignore_ascii_case("https"),
            scheme: url.scheme,
            user: url.userinfo,
            authority: url.authority,
            path: url.raw_path,
            query: url.query,
        })
    }

    pub fn port(&self) -> &'a str {
        port_of(self.authority).unwrap_or("")
    }

    /// The host without port and brackets.
    pub fn hostname(&self) -> &'a str {
        let host = match port_of(self.authority) {
            Some(port) => &self.authority[..self.authority.len() - port.len() - 1],
            None => self.authority,
        };
        host.strip_prefix('[')
            .and_then(|host| host.strip_suffix(']'))
            .unwrap_or(host)
    }

    /// The decoded username.
    pub fn username(&self) -> Option<String> {
        let user = self.user?;
        unescape(user.split_once(':').map_or(user, |(name, _)| name))
    }

    /// The first value of `key` in the query.
    pub fn query_value(&self, key: &str) -> Option<String> {
        self.query.split('&').find_map(|pair| {
            let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
            let decode = |text: &str| unescape(&text.replace('+', " "));
            (decode(name)? == key).then(|| decode(value))?
        })
    }
}

fn port_of(authority: &str) -> Option<&str> {
    let colon = authority.rfind(':')?;
    // A colon inside brackets is part of an address.
    (!authority[colon..].contains(']')).then(|| &authority[colon + 1..])
}
