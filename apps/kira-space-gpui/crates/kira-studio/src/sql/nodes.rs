//! Reading the token tree: names, quoting, keywords.

use super::{Node, NodeKind, SqlDialect, TokenOptions, tokenize};

pub(super) fn parse(dialect: SqlDialect, source: &str) -> Node {
    tokenize(source, &TokenOptions::for_dialect(dialect))
}

/// A column named `name` tokenises as a keyword in some dialects, so name positions take both.
pub(super) fn is_name(node: &Node) -> bool {
    matches!(
        node.kind,
        NodeKind::Identifier | NodeKind::QuotedIdentifier | NodeKind::Keyword
    )
}

pub(super) fn is_keyword(node: Option<&Node>, word: &str, source: &str) -> bool {
    node.is_some_and(|n| n.kind == NodeKind::Keyword && n.text(source).eq_ignore_ascii_case(word))
}

/// Strips one level of `"x"`, `` `x` `` or `[x]` quoting.
pub(super) fn unquote_ident(raw: &str) -> String {
    let inner = |close: char| {
        raw.len()
            .checked_sub(close.len_utf8())
            .filter(|&end| end >= 1 && raw.ends_with(close))
            .map(|end| &raw[1..end])
    };
    let unquoted = match raw.chars().next() {
        Some(q @ ('"' | '`')) => inner(q).map(|s| s.replace(&format!("{q}{q}"), &q.to_string())),
        Some('[') => inner(']').map(|s| s.replace("]]", "]")),
        _ => None,
    };
    unquoted.unwrap_or_else(|| raw.to_owned())
}

pub(super) fn unquoted_name(node: &Node, source: &str) -> String {
    let raw = node.text(source);
    if node.kind == NodeKind::QuotedIdentifier {
        unquote_ident(raw)
    } else {
        raw.to_owned()
    }
}

/// The names of a dotted name.
pub(super) fn split_composite(node: &Node, source: &str) -> Vec<String> {
    node.children
        .iter()
        .filter(|n| is_name(n))
        .map(|n| unquoted_name(n, source))
        .collect()
}

/// The tables and aliases of a name read off `[schema.]name`.
pub(super) fn qualified(node: &Node, source: &str) -> Option<(Option<String>, String)> {
    if node.kind == NodeKind::CompositeIdentifier {
        let mut parts = split_composite(node, source);
        let name = parts.pop()?;
        Some((parts.pop(), name))
    } else {
        is_name(node).then(|| (None, unquoted_name(node, source)))
    }
}
