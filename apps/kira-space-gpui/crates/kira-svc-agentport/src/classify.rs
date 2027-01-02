//! Splits a config value into literal and credential parts. Where a value stands, what names it
//! and what it looks like all count.

use kira_base::credshape;

/// Where a value stands in a config file.
#[derive(Clone, Copy)]
pub enum Place<'a> {
    /// A settings variable or a server's variable, with its name.
    Env(&'a str),
    /// A server header, with its name.
    Header(&'a str),
    Url,
    Command,
    /// A command argument, with the one before it, empty for the first.
    Arg(&'a str),
}

/// A piece of a value. A secret one holds the literal, so a part is never printed.
#[derive(PartialEq, Eq)]
pub struct Part {
    pub text: String,
    pub secret: bool,
}

impl Part {
    pub fn literal(text: &str) -> Self {
        Self {
            text: text.to_owned(),
            secret: false,
        }
    }

    pub fn secret(text: &str) -> Self {
        Self {
            text: text.to_owned(),
            secret: true,
        }
    }
}

/// Headers that carry no credential.
const SAFE_HEADERS: [&str; 4] = [
    "accept",
    "content-type",
    "user-agent",
    "mcp-protocol-version",
];
const SCHEMES: [&str; 3] = ["Bearer ", "Basic ", "token "];

/// `value`'s parts. An empty one, one with a reference and one without a credential is a single
/// literal.
pub fn classify(place: Place<'_>, value: &str) -> Vec<Part> {
    let plain = || vec![Part::literal(value)];
    if value.is_empty() || value.contains("${") || value.contains("{env:") {
        return plain();
    }
    match place {
        Place::Env(name) => {
            if credshape::name(name) || credshape::value(value) {
                split(value)
            } else {
                url_value(value)
            }
        }
        Place::Header(name) => {
            if SAFE_HEADERS.contains(&name.to_lowercase().as_str()) {
                plain()
            } else {
                split(value)
            }
        }
        Place::Url => url_parts(value),
        Place::Command => {
            if credshape::value(value) {
                vec![Part::secret(value)]
            } else {
                plain()
            }
        }
        Place::Arg(previous) => arg_parts(previous, value),
    }
}

pub fn has_secret(parts: &[Part]) -> bool {
    parts.iter().any(|part| part.secret)
}

/// An authorization scheme stays a literal before its secret.
fn split(value: &str) -> Vec<Part> {
    for scheme in SCHEMES {
        if let Some(rest) = value.strip_prefix(scheme)
            && !rest.is_empty()
        {
            return vec![Part::literal(scheme), Part::secret(rest)];
        }
    }
    vec![Part::secret(value)]
}

fn flag_name(text: &str) -> bool {
    credshape::name(text.trim_start_matches('-'))
}

/// `--flag=value`, or a value after a credential-named flag, else by its shape.
fn arg_parts(previous: &str, value: &str) -> Vec<Part> {
    if value.starts_with('-') {
        if let Some((flag, rest)) = value.split_once('=')
            && !rest.is_empty()
            && flag_name(flag)
        {
            let mut parts = vec![Part::literal(&format!("{flag}="))];
            parts.extend(split(rest));
            return parts;
        }
        return vec![Part::literal(value)];
    }
    if previous.starts_with('-') && !previous.contains('=') && flag_name(previous) {
        return split(value);
    }
    if credshape::value(value) {
        return vec![Part::secret(value)];
    }
    url_value(value)
}

/// A value that may be a URL, such as a connection string.
fn url_value(value: &str) -> Vec<Part> {
    if value.contains("://") {
        url_parts(value)
    } else {
        vec![Part::literal(value)]
    }
}

/// Splits off the user info, a credential-looking path segment and a query value whose parameter
/// is named like a credential or whose value looks like one.
fn url_parts(url: &str) -> Vec<Part> {
    let mut out = Vec::new();
    let mut rest = url;
    if let Some(at) = rest.find("://") {
        out.push(Part::literal(&rest[..at + 3]));
        rest = &rest[at + 3..];
        let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
        if let Some(at) = rest[..end].rfind('@').filter(|&at| at > 0) {
            out.push(Part::secret(&rest[..at]));
            out.push(Part::literal("@"));
            rest = &rest[at + 1..];
        }
    }
    let (base, query) = match rest.split_once('?') {
        Some((base, query)) => (base, Some(query)),
        None => (rest, None),
    };
    for (at, segment) in base.split('/').enumerate() {
        if at > 0 {
            out.push(Part::literal("/"));
        }
        if at > 0 && credshape::value(segment) {
            out.push(Part::secret(segment));
        } else {
            out.push(Part::literal(segment));
        }
    }
    if let Some(query) = query {
        out.push(Part::literal("?"));
        for (at, pair) in query.split('&').enumerate() {
            if at > 0 {
                out.push(Part::literal("&"));
            }
            match pair.split_once('=') {
                Some((key, value))
                    if !value.is_empty()
                        && (credshape::name(key)
                            || key.eq_ignore_ascii_case("key")
                            || credshape::value(value)) =>
                {
                    out.push(Part::literal(&format!("{key}=")));
                    out.push(Part::secret(value));
                }
                _ => out.push(Part::literal(pair)),
            }
        }
    }
    merge_literals(out)
}

/// Joins neighbouring literals and drops empty ones.
fn merge_literals(parts: Vec<Part>) -> Vec<Part> {
    let mut out: Vec<Part> = Vec::new();
    for part in parts {
        match out.last_mut() {
            Some(last) if !part.secret && !last.secret => last.text.push_str(&part.text),
            _ if part.text.is_empty() => {}
            _ => out.push(part),
        }
    }
    out
}
