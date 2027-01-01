//! The word scan of a shared script for credentials.

use std::sync::LazyLock;

use kira_base::credshape;
use kira_config::{Kind, Node};
use regex::Regex;

static URI_PASSWORD: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^[A-Za-z][A-Za-z0-9+.-]*://[^/\s:@]*:[^/\s@]+@").ok());

/// Whether `text` starts as an address that holds a password.
pub(crate) fn uri_password(text: &str) -> bool {
    URI_PASSWORD.as_ref().is_some_and(|p| p.is_match(text))
}

pub(crate) fn is_hex(word: &str) -> bool {
    word.chars().all(|c| c.is_ascii_hexdigit())
}

/// Whether one word of `text` holds a credential, such as a token in a script.
pub(crate) fn holds_credential(text: &str) -> bool {
    text.split_whitespace()
        .filter(|word| !word.contains("${"))
        .any(|word| {
            uri_password(word.trim_matches(['"', '\'']))
                || word
                    .split(|c| "\"'=:;,()[]{}<>|&".contains(c))
                    .any(|part| !part.is_empty() && !is_hex(part) && credshape::value(part))
        })
}

/// The line and path of the first string value holding a credential in one of its words.
pub(crate) fn scan(node: &Node, path: &[String]) -> Option<(usize, Vec<String>)> {
    let below = |name: String| [path, &[name]].concat();
    match node.kind() {
        Kind::Mapping => node
            .entries()
            .find_map(|(key, value)| scan(value, &below(key.value().to_owned()))),
        Kind::Sequence => node
            .children()
            .iter()
            .enumerate()
            .find_map(|(i, item)| scan(item, &below(i.to_string()))),
        Kind::Scalar if node.tag() == "!!str" && holds_credential(node.value()) => {
            Some((node.line(), path.to_vec()))
        }
        Kind::Scalar | Kind::Alias => None,
    }
}
