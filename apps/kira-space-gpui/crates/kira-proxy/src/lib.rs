//! The user's own proxy, from `HTTP_PROXY`, `HTTPS_PROXY` and `NO_PROXY`, and the connection
//! through it. The proxy itself is asked over plain TCP, TLS or SOCKS5, as its URL says.

#![forbid(unsafe_code)]

use std::io;
use std::net::IpAddr;

use std::sync::Arc;

use hyper::Uri;
use hyper::header::HeaderValue;
use hyper_util::client::proxy::matcher::Matcher;
use rustls::{ClientConfig, RootCertStore};

mod dial;

pub use dial::{Stream, dial_proxy, socks, tunnel};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Http,
    Https,
    Socks5,
}

#[derive(Clone, Debug)]
pub struct Proxy {
    pub kind: Kind,
    pub uri: Uri,
    /// `Proxy-Authorization` of an HTTP or HTTPS proxy.
    pub auth: Option<HeaderValue>,
    /// User and password of a SOCKS proxy.
    pub login: Option<(String, String)>,
}

impl Proxy {
    /// `host:port` of the proxy.
    pub fn address(&self) -> String {
        let port = self.uri.port_u16().unwrap_or(match self.kind {
            Kind::Http => 80,
            Kind::Https => 443,
            Kind::Socks5 => 1080,
        });
        format!("{}:{port}", self.uri.host().unwrap_or_default())
    }

    /// The host name the proxy's certificate is checked against.
    pub fn host(&self) -> &str {
        self.uri.host().unwrap_or_default().trim_matches(['[', ']'])
    }
}

/// The host of `host:port`, without an IPv6 literal's brackets.
pub fn host_of(authority: &str) -> &str {
    let host = match authority.rsplit_once(':') {
        Some((host, port)) if port.bytes().all(|byte| byte.is_ascii_digit()) => host,
        _ => authority,
    };
    host.trim_matches(['[', ']'])
}

fn either(var: &dyn Fn(&str) -> Option<String>, upper: &str) -> String {
    let set = |name: &str| var(name).filter(|value| !value.is_empty());
    set(upper)
        .or_else(|| set(&upper.to_lowercase()))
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

/// The proxy for `authority`, or `None`, from the variables `var` reads. Loopback is never proxied,
/// whatever `NO_PROXY` says.
pub fn lookup(
    var: &dyn Fn(&str) -> Option<String>,
    tls: bool,
    authority: &str,
) -> io::Result<Option<Proxy>> {
    let host = host_of(authority);
    if host == "localhost" || host.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback()) {
        return Ok(None);
    }
    let (ours, theirs) = split_no_proxy(&either(var, "NO_PROXY"));
    let port = authority.rsplit_once(':').map(|(_, port)| port);
    if ours.iter().any(|entry| entry.excludes(host, port)) {
        return Ok(None);
    }
    let matcher = Matcher::builder()
        .http(either(var, "HTTP_PROXY"))
        .https(either(var, "HTTPS_PROXY"))
        .no(theirs)
        .build();
    let scheme = if tls { "https" } else { "http" };
    let target = Uri::try_from(format!("{scheme}://{authority}/")).map_err(io::Error::other)?;
    let Some(found) = matcher.intercept(&target) else {
        return Ok(None);
    };
    let kind = match found.uri().scheme_str() {
        Some("http") => Kind::Http,
        Some("https") => Kind::Https,
        // Both send the engine's name to the proxy to resolve.
        Some("socks5" | "socks5h") => Kind::Socks5,
        _ => {
            return Err(io::Error::other(format!(
                "unsupported proxy scheme in {}",
                found.uri()
            )));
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

/// TLS settings that trust the system's roots, for the connection to an HTTPS proxy.
pub fn system_tls() -> io::Result<Arc<ClientConfig>> {
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let mut roots = RootCertStore::empty();
    roots.add_parsable_certificates(rustls_native_certs::load_native_certs().certs);
    let config = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(io::Error::other)?
        .with_root_certificates(roots)
        .with_no_client_auth();
    Ok(Arc::new(config))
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
