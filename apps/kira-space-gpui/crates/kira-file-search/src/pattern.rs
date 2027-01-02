//! A query as a matcher. A regular expression is read as the desktop always read it: `\b`, `\w`,
//! `\d` and `\s` are ASCII, `\Q…\E` is text, and a brace or bracket that makes no sense as syntax
//! is itself.
//!
//! The commit matcher below is apart from that: history search and the search over loaded commits
//! share it, with lookaround and back references.

use std::ops::Range;

use memchr::memmem::Finder;
use regex::bytes::{Regex, RegexBuilder};

use crate::query::{Query, SearchError};
use crate::utf16;

/// Each reader clones it: one shared `Regex` makes the readers wait on its scratch space.
#[derive(Clone)]
pub(crate) enum Pattern {
    /// A case-sensitive plain query.
    Literal(Box<Finder<'static>>),
    Regex(Box<Regex>),
}

impl Pattern {
    pub(crate) fn new(query: &Query) -> Result<Self, SearchError> {
        if query.query.is_empty() {
            return Err(SearchError::EmptyQuery);
        }
        if !query.regex && !query.whole_word && query.case_sensitive {
            let finder = Finder::new(query.query.as_bytes()).into_owned();
            return Ok(Self::Literal(Box::new(finder)));
        }
        let mut pattern = if query.regex {
            translate(&query.query)?
        } else {
            regex::escape(&query.query)
        };
        if query.whole_word {
            pattern = format!(r"(?-u:\b)(?:{pattern})(?-u:\b)");
        }
        RegexBuilder::new(&pattern)
            .case_insensitive(!query.case_sensitive)
            .build()
            .map(|regex| Self::Regex(Box::new(regex)))
            .map_err(|error| SearchError::Pattern(error.to_string()))
    }

    /// Up to `max` matches of one line as byte ranges, in order, none overlapping.
    pub(crate) fn on_line(&self, line: &[u8], max: usize) -> Vec<(usize, usize)> {
        match self {
            Self::Literal(finder) => {
                let length = finder.needle().len();
                finder
                    .find_iter(line)
                    .take(max)
                    .map(|start| (start, start + length))
                    .collect()
            }
            Self::Regex(regex) => {
                let text = utf16::lossy(line);
                let mut found = regex
                    .find_iter(text.as_bytes())
                    .map(|m| (m.start(), m.end()))
                    // An empty match may fall inside a character.
                    .filter(|&(start, _)| text.is_char_boundary(start))
                    .take(max)
                    .collect::<Vec<_>>();
                if text.len() != line.len() {
                    map_back(line, &mut found);
                }
                found
            }
        }
    }
}

/// Offsets in the lossy text as offsets in `line`; they ascend and sit on character edges.
fn map_back(line: &[u8], found: &mut [(usize, usize)]) {
    // Lossy and original length of every character or invalid byte, in order.
    let mut steps = line.utf8_chunks().flat_map(|chunk| {
        let valid = chunk.valid().chars().map(|c| (c.len_utf8(), c.len_utf8()));
        let bad = chunk
            .invalid()
            .iter()
            .map(|_| (char::REPLACEMENT_CHARACTER.len_utf8(), 1));
        valid.chain(bad)
    });
    let (mut lossy, mut real) = (0, 0);
    let mut back = |offset: usize| {
        while lossy < offset {
            let Some((wide, narrow)) = steps.next() else {
                break;
            };
            lossy += wide;
            real += narrow;
        }
        real
    };
    for (start, end) in found {
        *start = back(*start);
        *end = back(*end);
    }
}

const DIGIT: &str = "0-9";
const WORD: &str = "0-9A-Za-z_";
const SPACE: &str = r"\t\n\f\r ";

/// One pass over a user's expression into the dialect of `regex`.
fn translate(pattern: &str) -> Result<String, SearchError> {
    let mut out = String::with_capacity(pattern.len());
    let mut rest = pattern;
    while let Some(c) = rest.chars().next() {
        rest = &rest[c.len_utf8()..];
        match c {
            '\\' => rest = escape(&mut out, rest, false),
            '[' => rest = class(&mut out, rest)?,
            '{' if !repetition(rest) => out.push_str(r"\{"),
            c => out.push(c),
        }
    }
    Ok(out)
}

/// Writes the class whose `[` was just read and returns what follows it. Items are read as Go reads
/// them and every literal is escaped, so no `-`, `&&` or `~~` becomes an operator of `regex`.
fn class<'a>(out: &mut String, mut rest: &'a str) -> Result<&'a str, SearchError> {
    out.push('[');
    if let Some(after) = rest.strip_prefix('^') {
        out.push('^');
        rest = after;
    }
    // A `]` first in a class is itself.
    let mut first = true;
    while !rest.is_empty() {
        if !first && let Some(after) = rest.strip_prefix(']') {
            out.push(']');
            return Ok(after);
        }
        first = false;
        if let Some(length) = rest.strip_prefix('[').and_then(named_class) {
            out.push_str(&rest[..=length]);
            rest = &rest[length + 1..];
            continue;
        }
        if is_set(rest) {
            rest = escape(out, &rest[1..], true);
            continue;
        }
        rest = member(out, rest);
        // A `-` before the closing `]` is itself.
        let Some(high) = rest
            .strip_prefix('-')
            .filter(|high| !high.is_empty() && !high.starts_with(']'))
        else {
            continue;
        };
        if is_set(high) {
            return Err(SearchError::Pattern(
                "invalid character class range".to_owned(),
            ));
        }
        out.push('-');
        rest = member(out, high);
    }
    // Never closed: the library refuses it.
    Ok(rest)
}

/// Whether `rest` starts with an escape for a set of characters.
fn is_set(rest: &str) -> bool {
    rest.strip_prefix('\\')
        .is_some_and(|tail| tail.starts_with(['d', 'D', 'w', 'W', 's', 'S', 'p', 'P']))
}

/// Writes one character of a class, escaped or not, and returns what follows it.
fn member<'a>(out: &mut String, rest: &'a str) -> &'a str {
    if let Some(escaped) = rest.strip_prefix('\\') {
        return escape(out, escaped, true);
    }
    let mut chars = rest.chars();
    if let Some(c) = chars.next() {
        if "[]^-&~".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    chars.as_str()
}

/// The length of a `:name:]` at the start of `rest`.
fn named_class(rest: &str) -> Option<usize> {
    let body = rest.strip_prefix(':')?;
    let end = body.find(":]")?;
    let name = body[..end].strip_prefix('^').unwrap_or(&body[..end]);
    (!name.is_empty() && name.bytes().all(|b| b.is_ascii_lowercase())).then_some(end + 3)
}

/// Whether `rest`, after a `{`, is `n}`, `n,}` or `n,m}`.
fn repetition(rest: &str) -> bool {
    let digits = |s: &str| s.len() - s.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let first = digits(rest);
    if first == 0 {
        return false;
    }
    let mut after = &rest[first..];
    if let Some(upper) = after.strip_prefix(',') {
        after = &upper[digits(upper)..];
    }
    after.starts_with('}')
}

/// Writes the escape whose `\` was just read and returns what follows it.
fn escape<'a>(out: &mut String, rest: &'a str, in_class: bool) -> &'a str {
    let Some(c) = rest.chars().next() else {
        out.push('\\');
        return rest;
    };
    let after = &rest[c.len_utf8()..];
    // Brackets around a set also make it one item inside a class. A negated set is written in
    // Unicode mode, so it never matches part of a character.
    let class = |out: &mut String, set: &str, negated: bool| {
        out.push_str(if negated { "[^" } else { "[" });
        out.push_str(set);
        out.push(']');
    };
    match c {
        'd' | 'D' => class(out, DIGIT, c == 'D'),
        'w' | 'W' => class(out, WORD, c == 'W'),
        's' | 'S' => class(out, SPACE, c == 'S'),
        'b' | 'B' if !in_class => {
            out.extend(['(', '?', '-', 'u', ':', '\\', c, ')']);
        }
        'Q' => {
            let (text, tail) = after.split_once(r"\E").unwrap_or((after, ""));
            out.push_str(&regex::escape(text));
            return tail;
        }
        // `\<` and `\>` are word edges to the library, text to the user.
        '<' | '>' => out.push(c),
        '0'..='7' => return octal(out, rest),
        // The brace of `\x{…}` or `\p{…}` belongs to the escape.
        'x' | 'p' | 'P' if after.starts_with('{') => {
            let end = after.find('}').map_or(after.len(), |at| at + 1);
            out.extend(['\\', c]);
            out.push_str(&after[..end]);
            return &after[end..];
        }
        c => out.extend(['\\', c]),
    }
    after
}

/// `\0`, `\12` or `\123`. A lone `\1` to `\7` would be a back reference, which is refused.
fn octal<'a>(out: &mut String, rest: &'a str) -> &'a str {
    let length = rest
        .bytes()
        .take(3)
        .take_while(|b| (b'0'..=b'7').contains(b))
        .count();
    let (digits, after) = rest.split_at(length);
    match u32::from_str_radix(digits, 8) {
        Ok(value) if length > 1 || digits == "0" => {
            out.push_str(&format!(r"\x{{{value:x}}}"));
        }
        _ => {
            out.push('\\');
            out.push_str(digits);
        }
    }
    after
}

const MIN_SHA_PREFIX: usize = 4;
const MAX_SHA_PREFIX: usize = 40;

/// A commit query as the user typed it.
#[derive(Clone, Copy, Debug, Default)]
pub struct CommitQuery<'a> {
    pub text: &'a str,
    pub case_sensitive: bool,
    pub whole_word: bool,
    pub regex: bool,
}

#[derive(Clone, Debug)]
pub struct CommitPattern {
    regex: fancy_regex::Regex,
}

impl CommitPattern {
    /// An expression that runs into the library's backtrack limit matches nothing.
    pub fn is_match(&self, text: &str) -> bool {
        self.regex.is_match(text).unwrap_or(false)
    }

    /// The matched ranges, left to right, empty matches left out.
    pub fn ranges(&self, text: &str) -> Vec<Range<usize>> {
        self.regex
            .find_iter(text)
            .map_while(Result::ok)
            .map(|m| m.range())
            .filter(|range| !range.is_empty())
            .collect()
    }
}

#[derive(Clone, Debug)]
pub struct Compiled {
    pub pattern: CommitPattern,
    /// In lower case.
    pub sha_prefix: Option<String>,
}

#[derive(Clone, Debug)]
pub enum CompiledQuery {
    Empty,
    Invalid(String),
    Ok(Compiled),
}

pub fn compile_commit_query(query: CommitQuery<'_>) -> CompiledQuery {
    let text = query.text;
    if text.is_empty() {
        return CompiledQuery::Empty;
    }
    let mut source = if query.regex {
        text.to_owned()
    } else {
        regex::escape(text)
    };
    if query.whole_word {
        source = format!("(?<![0-9A-Za-z_])(?:{source})(?![0-9A-Za-z_])");
    }
    match fancy_regex::RegexBuilder::new(&source)
        .case_insensitive(!query.case_sensitive)
        .build()
    {
        Ok(regex) => {
            let hex = (MIN_SHA_PREFIX..=MAX_SHA_PREFIX).contains(&text.len())
                && text.bytes().all(|b| b.is_ascii_hexdigit());
            CompiledQuery::Ok(Compiled {
                pattern: CommitPattern { regex },
                sha_prefix: hex.then(|| text.to_ascii_lowercase()),
            })
        }
        Err(error) => {
            let message = error.to_string();
            let last = message.lines().last().unwrap_or_default();
            CompiledQuery::Invalid(last.strip_prefix("error: ").unwrap_or(last).to_owned())
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchField {
    Subject,
    Body,
    AuthorName,
    AuthorEmail,
    CommitterName,
    CommitterEmail,
    Sha,
    RefName,
    TagAnnotation,
    ChangeRequestNumber,
    ChangeRequestTitle,
}

impl SearchField {
    /// Its name on the wire.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Subject => "subject",
            Self::Body => "body",
            Self::AuthorName => "authorName",
            Self::AuthorEmail => "authorEmail",
            Self::CommitterName => "committerName",
            Self::CommitterEmail => "committerEmail",
            Self::Sha => "sha",
            Self::RefName => "refName",
            Self::TagAnnotation => "tagAnnotation",
            Self::ChangeRequestNumber => "changeRequestNumber",
            Self::ChangeRequestTitle => "changeRequestTitle",
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct CommitFields<'a> {
    pub sha: &'a str,
    pub subject: &'a str,
    pub body: &'a str,
    pub author_name: &'a str,
    pub author_email: &'a str,
    pub committer_name: &'a str,
    pub committer_email: &'a str,
}

/// The fields of one commit that match, in the order a result lists them.
pub fn match_commit_fields(fields: CommitFields<'_>, query: &Compiled) -> Vec<SearchField> {
    use SearchField as F;
    let test = |text: &str| query.pattern.is_match(text);
    let mut hits = Vec::new();
    if test(fields.subject) {
        hits.push(F::Subject);
    }
    if !fields.body.is_empty() && test(fields.body) {
        hits.push(F::Body);
    }
    for (text, field) in [
        (fields.author_name, F::AuthorName),
        (fields.author_email, F::AuthorEmail),
        (fields.committer_name, F::CommitterName),
        (fields.committer_email, F::CommitterEmail),
    ] {
        if test(text) {
            hits.push(field);
        }
    }
    let prefixed = query
        .sha_prefix
        .as_ref()
        .is_some_and(|prefix| fields.sha.to_ascii_lowercase().starts_with(prefix));
    if prefixed {
        hits.push(F::Sha);
    }
    hits
}

#[cfg(test)]
#[path = "commit_tests.rs"]
mod commit_tests;
