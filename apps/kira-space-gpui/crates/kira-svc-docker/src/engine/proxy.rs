//! `HTTP_PROXY`, `HTTPS_PROXY` and `NO_PROXY` for an engine reached over TCP. The proxy itself is
//! asked over plain TCP, TLS or SOCKS5, as its URL says.

use std::io;
use std::net::IpAddr;

use hyper::Uri;
use hyper::header::HeaderValue;
use hyper_util::client::proxy::matcher::Matcher;

use super::endpoint::Env;
use super::error::EngineError;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Http,
    Https,
    Socks5,
}

#[derive(Clone, Debug)]
pub(crate) struct Proxy {
    pub(crate) kind: Kind,
    pub(crate) uri: Uri,
    /// `Proxy-Authorization` of an HTTP or HTTPS proxy.
    pub(crate) auth: Option<HeaderValue>,
    /// User and password of a SOCKS proxy.
    pub(crate) login: Option<(String, String)>,
}

impl Proxy {
    /// `host:port` of the proxy.
    pub(crate) fn address(&self) -> String {
        let port = self.uri.port_u16().unwrap_or(match self.kind {
            Kind::Http => 80,
            Kind::Https => 443,
            Kind::Socks5 => 1080,
        });
        format!("{}:{port}", self.uri.host().unwrap_or_default())
    }

    /// The host name the proxy's certificate is checked against.
    pub(crate) fn host(&self) -> &str {
        self.uri.host().unwrap_or_default().trim_matches(['[', ']'])
    }
}

/// The host of `host:port`, without an IPv6 literal's brackets.
pub(crate) fn host_of(authority: &str) -> &str {
    let host = match authority.rsplit_once(':') {
        Some((host, port)) if port.bytes().all(|byte| byte.is_ascii_digit()) => host,
        _ => authority,
    };
    host.trim_matches(['[', ']'])
}

fn either(env: &Env, upper: &str) -> String {
    env.var(upper)
        .or_else(|| env.var(&upper.to_lowercase()))
        .unwrap_or_default()
}

/// A `NO_PROXY` entry the matcher does not read as Go does: one with a port, which it ignores, and
/// one with a leading dot, which it lets match the domain itself.
struct Exclusion {
    host: String,
    port: Option<String>,
    /// Only names under `host`.
    below: bool,
}

impl Exclusion {
    fn excludes(&self, host: &str, port: Option<&str>) -> bool {
        if self.port.is_some() && self.port.as_deref() != port {
            return false;
        }
        let host = host.to_ascii_lowercase();
        let under = host
            .strip_suffix(&self.host)
            .is_some_and(|rest| rest.ends_with('.'));
        under || (!self.below && host == self.host)
    }
}

/// The entries handled here, and the rest for the matcher.
fn split_no_proxy(list: &str) -> (Vec<Exclusion>, String) {
    let mut ours = Vec::new();
    let mut theirs = Vec::new();
    for entry in list.split(',').map(str::trim).filter(|e| !e.is_empty()) {
        // An IPv6 address without brackets has no port.
        let port = entry.rsplit_once(':').filter(|(host, port)| {
            (!host.contains(':') || host.ends_with(']'))
                && !port.is_empty()
                && port.bytes().all(|byte| byte.is_ascii_digit())
        });
        let (host, port) = match port {
            Some((host, port)) => (host, Some(port.to_owned())),
            None => (entry, None),
        };
        let name = host.strip_prefix('*').unwrap_or(host);
        let below = name.starts_with('.');
        if port.is_none() && !below {
            theirs.push(entry);
            continue;
        }
        ours.push(Exclusion {
            host: name.trim_matches(['.', '[', ']']).to_ascii_lowercase(),
            port,
            below,
        });
    }
    (ours, theirs.join(","))
}

/// The proxy for `authority`, or `None`. Loopback is never proxied, whatever `NO_PROXY` says.
pub(crate) fn lookup(env: &Env, tls: bool, authority: &str) -> Result<Option<Proxy>, EngineError> {
    let host = host_of(authority);
    if host == "localhost" || host.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback()) {
        return Ok(None);
    }
    let (ours, theirs) = split_no_proxy(&either(env, "NO_PROXY"));
    let port = authority.rsplit_once(':').map(|(_, port)| port);
    if ours.iter().any(|entry| entry.excludes(host, port)) {
        return Ok(None);
    }
    let matcher = Matcher::builder()
        .http(either(env, "HTTP_PROXY"))
        .https(either(env, "HTTPS_PROXY"))
        .no(theirs)
        .build();
    let scheme = if tls { "https" } else { "http" };
    let target =
        Uri::try_from(format!("{scheme}://{authority}/")).map_err(EngineError::transport)?;
    let Some(found) = matcher.intercept(&target) else {
        return Ok(None);
    };
    let kind = match found.uri().scheme_str() {
        Some("http") => Kind::Http,
        Some("https") => Kind::Https,
        // Both send the engine's name to the proxy to resolve.
        Some("socks5" | "socks5h") => Kind::Socks5,
        _ => {
            return Err(EngineError::transport(io::Error::other(format!(
                "unsupported proxy scheme in {}",
                found.uri()
            ))));
        }
    };
    Ok(Some(Proxy {
        kind,
        uri: found.uri().clone(),
        auth: found.basic_auth().cloned(),
        login: found
            .raw_auth()
            .map(|(user, pass)| (user.to_owned(), pass.to_owned())),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_proxy_reads_ports_and_leading_dots_as_go_does() {
        let (ours, theirs) =
            split_no_proxy("engine.corp:2376, .foo.com,*.bar.com,baz.com,[fd00::1]:2376,fd00::2");
        assert_eq!(theirs, "baz.com,fd00::2");
        let excluded = |host: &str, port: &str| ours.iter().any(|e| e.excludes(host, Some(port)));
        assert!(excluded("engine.corp", "2376") && !excluded("engine.corp", "2375"));
        assert!(excluded("a.Foo.com", "1") && !excluded("foo.com", "1"));
        assert!(excluded("a.bar.com", "1") && !excluded("bar.com", "1"));
        assert!(excluded("fd00::1", "2376") && !excluded("notfoo.com", "1"));
    }
}
