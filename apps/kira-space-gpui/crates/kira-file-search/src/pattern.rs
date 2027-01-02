//! A query as a matcher. A regular expression is read as the desktop always read it: `\b`, `\w`,
//! `\d` and `\s` are ASCII, `\Q…\E` is text, and a brace or bracket that makes no sense as syntax
//! is itself.

use memchr::memmem::Finder;
use regex::bytes::{Regex, RegexBuilder};

use crate::query::{Query, SearchError};
use crate::utf16;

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
            translate(&query.query)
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
fn translate(pattern: &str) -> String {
    let mut out = String::with_capacity(pattern.len());
    let mut rest = pattern;
    // Open `[`s; 0 is outside a class.
    let mut class = 0;
    while let Some(c) = rest.chars().next() {
        rest = &rest[c.len_utf8()..];
        match c {
            '\\' => rest = escape(&mut out, rest, class > 0),
            '[' if class == 0 => {
                class = 1;
                out.push('[');
                // A `]` first in a class is itself.
                if let Some(after) = rest.strip_prefix('^') {
                    out.push('^');
                    rest = after;
                }
                if let Some(after) = rest.strip_prefix(']') {
                    out.push_str(r"\]");
                    rest = after;
                }
            }
            '[' => match named_class(rest) {
                Some(length) => {
                    out.push('[');
                    out.push_str(&rest[..length]);
                    rest = &rest[length..];
                }
                None => out.push_str(r"\["),
            },
            ']' if class > 0 => {
                class = 0;
                out.push(']');
            }
            '&' | '-' | '~' if class > 0 && rest.starts_with(c) => {
                rest = &rest[1..];
                out.extend(['\\', c, '\\', c]);
            }
            '{' if class == 0 && !repetition(rest) => out.push_str(r"\{"),
            c => out.push(c),
        }
    }
    out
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
    let class = |out: &mut String, set: &str, negated: bool| {
        // A negated set is written in Unicode mode, so it never matches part of a character.
        if negated {
            out.push_str("[^");
        } else if !in_class {
            out.push('[');
        }
        out.push_str(set);
        if negated || !in_class {
            out.push(']');
        }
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
