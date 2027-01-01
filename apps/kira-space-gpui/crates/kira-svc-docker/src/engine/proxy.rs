//! `HTTP_PROXY`, `HTTPS_PROXY` and `NO_PROXY` for an engine reached over TCP.

use std::io;
use std::net::IpAddr;

use hyper::Uri;
use hyper::header::HeaderValue;
use hyper_util::client::proxy::matcher::Matcher;

use super::endpoint::Env;
use super::error::EngineError;

#[derive(Clone, Debug)]
pub(crate) struct Proxy {
    pub(crate) uri: Uri,
    pub(crate) auth: Option<HeaderValue>,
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

/// The proxy for `authority`, or `None`. Loopback is never proxied, whatever `NO_PROXY` says.
pub(crate) fn lookup(env: &Env, tls: bool, authority: &str) -> Result<Option<Proxy>, EngineError> {
    let host = host_of(authority);
    if host == "localhost" || host.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback()) {
        return Ok(None);
    }
    let matcher = Matcher::builder()
        .http(either(env, "HTTP_PROXY"))
        .https(either(env, "HTTPS_PROXY"))
        .no(either(env, "NO_PROXY"))
        .build();
    let scheme = if tls { "https" } else { "http" };
    let target =
        Uri::try_from(format!("{scheme}://{authority}/")).map_err(EngineError::transport)?;
    let Some(found) = matcher.intercept(&target) else {
        return Ok(None);
    };
    if found.uri().scheme_str() != Some("http") {
        return Err(EngineError::transport(io::Error::other(format!(
            "unsupported proxy scheme in {}",
            found.uri()
        ))));
    }
    Ok(Some(Proxy {
        uri: found.uri().clone(),
        auth: found.basic_auth().cloned(),
    }))
}
