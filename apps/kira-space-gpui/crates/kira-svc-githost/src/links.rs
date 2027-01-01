//! Addresses of remotes and links. The path stays as written until it is split: a WHATWG parser
//! (`url`) folds `..`, ports and host names, so other links would match than the ones Go matched.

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

const QUERY: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'~');

pub fn path_escape(segment: &str) -> String {
    utf8_percent_encode(segment, SEGMENT).to_string()
}

pub fn query_escape(value: &str) -> String {
    utf8_percent_encode(value, QUERY)
        .to_string()
        .replace("%20", "+")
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
    /// Refuses what Go's parser refuses and everything a browser could read as another host.
    pub fn parse(raw: &'a str) -> Option<Self> {
        if raw.chars().any(|c| c.is_control() || c == ' ' || c == '\\') {
            return None;
        }
        let (scheme, rest) = raw.split_once("://")?;
        let valid_scheme = scheme.starts_with(|c: char| c.is_ascii_alphabetic())
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c));
        if !valid_scheme {
            return None;
        }
        let rest = rest.split_once('#').map_or(rest, |(before, _)| before);
        let (rest, query) = rest.split_once('?').unwrap_or((rest, ""));
        let (authority, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
        let (user, authority) = match authority.rsplit_once('@') {
            Some((user, host)) => (Some(user), host),
            None => (None, authority),
        };
        let user_ok = user.is_none_or(|user| {
            user.chars()
                .all(|c| c.is_ascii_alphanumeric() || "-._:~!$&'()*+,;=%@".contains(c))
        });
        let host_ok = authority.chars().all(|c| {
            !c.is_ascii() || c.is_ascii_alphanumeric() || "-._~!$&'()*+,;=:[]".contains(c)
        });
        let port_ok =
            port_of(authority).is_none_or(|port| port.bytes().all(|b| b.is_ascii_digit()));
        if !user_ok || !host_ok || !port_ok || unescape(path).is_none() {
            return None;
        }
        Some(Self {
            https: scheme.eq_ignore_ascii_case("https"),
            scheme,
            user,
            authority,
            path,
            query,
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
