//! The token tree the schema features walk: statements, parentheses, dotted names.

use std::collections::HashSet;

use super::lex::{LexOptions, SpanKind, scan_span};
use super::split::is_space;
use super::{SqlDialect, keywords_for};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeKind {
    Script,
    Statement,
    Parens,
    /// `name ('.' name)+`.
    CompositeIdentifier,
    Identifier,
    QuotedIdentifier,
    Keyword,
    Null,
    String,
    Number,
    Operator,
    Punctuation,
    OpenParen,
    CloseParen,
    Semicolon,
    Dot,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Node {
    pub kind: NodeKind,
    pub from: usize,
    pub to: usize,
    pub children: Vec<Node>,
}

impl Node {
    fn leaf(kind: NodeKind, from: usize, to: usize) -> Self {
        Self {
            kind,
            from,
            to,
            children: Vec::new(),
        }
    }

    fn group(kind: NodeKind, children: Vec<Node>) -> Self {
        let from = children.first().map_or(0, |c| c.from);
        let to = children.last().map_or(from, |c| c.to);
        Self {
            kind,
            from,
            to,
            children,
        }
    }

    pub fn text<'a>(&self, source: &'a str) -> &'a str {
        &source[self.from..self.to]
    }
}

pub struct TokenOptions<'a> {
    pub lex: LexOptions,
    pub keywords: &'a HashSet<&'static str>,
    /// Quote characters of a quoted identifier, not of a string.
    pub identifier_quotes: &'a str,
}

impl TokenOptions<'static> {
    pub fn for_dialect(dialect: SqlDialect) -> Self {
        Self {
            lex: dialect.lex_options(),
            keywords: keywords_for(dialect),
            identifier_quotes: dialect.identifier_quotes(),
        }
    }
}

fn is_name(node: Option<&Node>) -> bool {
    node.is_some_and(|n| {
        matches!(
            n.kind,
            NodeKind::Identifier | NodeKind::QuotedIdentifier | NodeKind::Keyword
        )
    })
}

fn group_composite(nodes: Vec<Node>) -> Vec<Node> {
    let dotted = |at: usize| {
        nodes.get(at).is_some_and(|n| n.kind == NodeKind::Dot) && is_name(nodes.get(at + 1))
    };
    let mut ends = Vec::new();
    let mut i = 0;
    while i < nodes.len() {
        let mut j = i + 1;
        if is_name(nodes.get(i)) {
            while dotted(j) {
                j += 2;
            }
        }
        ends.push(j);
        i = j;
    }
    let mut rest = nodes.into_iter();
    let mut out = Vec::with_capacity(ends.len());
    let mut at = 0;
    for end in ends {
        let mut parts: Vec<Node> = rest.by_ref().take(end - at).collect();
        at = end;
        if parts.len() > 1 {
            out.push(Node::group(NodeKind::CompositeIdentifier, parts));
        } else if let Some(node) = parts.pop() {
            out.push(node);
        }
    }
    out
}

fn group_statements(nodes: Vec<Node>) -> Vec<Node> {
    let mut statements = Vec::new();
    let mut current = Vec::new();
    for node in nodes {
        if node.kind == NodeKind::Semicolon {
            if !current.is_empty() {
                current.push(node);
                statements.push(Node::group(
                    NodeKind::Statement,
                    std::mem::take(&mut current),
                ));
            }
            continue;
        }
        current.push(node);
    }
    if !current.is_empty() {
        statements.push(Node::group(NodeKind::Statement, current));
    }
    statements
}

fn is_digit(b: Option<&u8>) -> bool {
    b.is_some_and(u8::is_ascii_digit)
}

/// Digits, `1.5`, `1e-6`, `0x1F`.
fn number_end(bytes: &[u8], start: usize) -> usize {
    let digits = |mut i: usize| {
        while is_digit(bytes.get(i)) {
            i += 1;
        }
        i
    };
    if bytes[start] == b'0' && matches!(bytes.get(start + 1), Some(b'x' | b'X')) {
        let mut i = start + 2;
        while bytes.get(i).is_some_and(u8::is_ascii_hexdigit) {
            i += 1;
        }
        return i;
    }
    let mut i = digits(start);
    if bytes.get(i) == Some(&b'.') && is_digit(bytes.get(i + 1)) {
        i = digits(i + 1);
    }
    if matches!(bytes.get(i), Some(b'e' | b'E')) {
        let mut j = i + 1;
        if matches!(bytes.get(j), Some(b'+' | b'-')) {
            j += 1;
        }
        if is_digit(bytes.get(j)) {
            i = digits(j);
        }
    }
    i
}

fn is_ident_start(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_' || !c.is_ascii()
}

fn is_ident_part(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '$' || !c.is_ascii()
}

fn is_operator(b: u8) -> bool {
    b"=<>+-*/%|!".contains(&b)
}

struct Scanner<'a> {
    source: &'a str,
    options: &'a TokenOptions<'a>,
}

impl Scanner<'_> {
    /// One flat level; a parenthesis recurses. Returns the tokens and where it stopped.
    fn level(&self, start: usize, inside: bool) -> (Vec<Node>, usize) {
        let bytes = self.source.as_bytes();
        let mut nodes = Vec::new();
        let mut i = start;
        while let Some(c) = self.source[i..].chars().next() {
            if inside && c == ')' {
                break;
            }
            if is_space(c) {
                i += c.len_utf8();
                continue;
            }
            if let Some(span) = scan_span(self.source, i, &self.options.lex) {
                let kind = match span.kind {
                    SpanKind::LineComment | SpanKind::BlockComment => None,
                    SpanKind::BracketIdent => Some(NodeKind::QuotedIdentifier),
                    SpanKind::Quote(q)
                        if self.options.identifier_quotes.contains(char::from(q)) =>
                    {
                        Some(NodeKind::QuotedIdentifier)
                    }
                    SpanKind::Quote(_) | SpanKind::DollarQuote => Some(NodeKind::String),
                };
                nodes.extend(kind.map(|kind| Node::leaf(kind, span.start, span.end)));
                i = span.end;
                continue;
            }
            let (node, next) = match c {
                '(' => self.parens(i),
                _ if c.is_ascii_digit() || (c == '.' && is_digit(bytes.get(i + 1))) => {
                    let end = number_end(bytes, i);
                    (Node::leaf(NodeKind::Number, i, end), end)
                }
                _ if is_ident_start(c) && !is_space(c) => self.word(i),
                _ if c.is_ascii() && is_operator(c as u8) => {
                    let end = bytes[i..]
                        .iter()
                        .position(|b| !is_operator(*b))
                        .map_or(bytes.len(), |at| i + at);
                    (Node::leaf(NodeKind::Operator, i, end), end)
                }
                _ => {
                    let kind = match c {
                        ';' => NodeKind::Semicolon,
                        '.' => NodeKind::Dot,
                        _ => NodeKind::Punctuation,
                    };
                    let end = i + c.len_utf8();
                    (Node::leaf(kind, i, end), end)
                }
            };
            nodes.push(node);
            i = next;
        }
        (nodes, i)
    }

    fn parens(&self, i: usize) -> (Node, usize) {
        let (inner, stop) = self.level(i + 1, true);
        let mut children = vec![Node::leaf(NodeKind::OpenParen, i, i + 1)];
        children.extend(group_composite(inner));
        let mut to = stop;
        if self.source.as_bytes().get(stop) == Some(&b')') {
            to = stop + 1;
            children.push(Node::leaf(NodeKind::CloseParen, stop, to));
        }
        let mut node = Node::group(NodeKind::Parens, children);
        node.to = to;
        (node, to)
    }

    fn word(&self, start: usize) -> (Node, usize) {
        let end = self.source[start..]
            .char_indices()
            .skip(1)
            .find(|(_, c)| !is_ident_part(*c))
            .map_or(self.source.len(), |(at, _)| start + at);
        let lower = self.source[start..end].to_lowercase();
        let kind = if lower == "null" {
            NodeKind::Null
        } else if self.options.keywords.contains(lower.as_str()) {
            NodeKind::Keyword
        } else {
            NodeKind::Identifier
        };
        (Node::leaf(kind, start, end), end)
    }
}

/// The `Script` tree of `source`. It never fails: an unterminated run ends at the end.
pub fn tokenize(source: &str, options: &TokenOptions<'_>) -> Node {
    let (nodes, _) = Scanner { source, options }.level(0, false);
    Node {
        kind: NodeKind::Script,
        from: 0,
        to: source.len(),
        children: group_statements(group_composite(nodes)),
    }
}
