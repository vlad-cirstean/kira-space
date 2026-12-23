//! The statement splitter behind "Run statement" and "Run all". A wrong split runs the wrong SQL.

use super::lex::{LexOptions, SpanKind, scan_span};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Statement {
    /// Trimmed; `start` and `end` are not.
    pub text: String,
    pub start: usize,
    pub end: usize,
    /// The terminator when a `DELIMITER` line changed it.
    pub delimiter: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Directive {
    pub start: usize,
    pub end: usize,
    pub delimiter: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Script {
    pub statements: Vec<Statement>,
    pub directives: Vec<Directive>,
}

/// The white space of the web's `\s` and `trim`, which the two sides must agree on.
pub(super) fn is_space(c: char) -> bool {
    c == '\u{feff}' || (c.is_whitespace() && c != '\u{85}')
}

fn trim(text: &str) -> &str {
    text.trim_matches(is_space)
}

fn is_word_byte(b: Option<u8>) -> bool {
    b.is_some_and(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'$' | b'@' | b'.'))
}

/// The lowercase word that starts at `i`, when a whole word starts there.
fn word_at(source: &str, i: usize) -> Option<String> {
    let bytes = source.as_bytes();
    let before = i.checked_sub(1).map(|at| bytes[at]);
    if is_word_byte(before) || !(bytes[i].is_ascii_alphabetic() || bytes[i] == b'_') {
        return None;
    }
    let mut j = i;
    while bytes
        .get(j)
        .is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_')
    {
        j += 1;
    }
    (!is_word_byte(bytes.get(j).copied())).then(|| source[i..j].to_ascii_lowercase())
}

/// The word after white space at `from`.
fn next_word(source: &str, from: usize) -> String {
    let rest = source.get(from..).unwrap_or_default();
    let word = rest.trim_start_matches(is_space);
    if word.len() == rest.len() {
        return String::new();
    }
    word.chars()
        .take_while(char::is_ascii_alphabetic)
        .take(24)
        .collect::<String>()
        .to_ascii_lowercase()
}

/// `after` white space, then the rest; `None` when no white space leads.
fn spaced(text: &str) -> Option<&str> {
    let rest = text.trim_start_matches(is_space);
    (rest.len() < text.len()).then_some(rest)
}

fn keyword<'a>(text: &'a str, word: &str) -> Option<&'a str> {
    let head = text.get(..word.len())?;
    head.eq_ignore_ascii_case(word).then(|| &text[word.len()..])
}

/// `create [or replace] [definer = x] [temp[orary]] trigger|procedure|function|event`.
fn is_compound_create(text: &str) -> bool {
    let Some(mut rest) = keyword(text, "create").and_then(spaced) else {
        return false;
    };
    if let Some(next) = keyword(rest, "or")
        .and_then(spaced)
        .and_then(|r| keyword(r, "replace"))
        .and_then(spaced)
    {
        rest = next;
    }
    if let Some(value) = keyword(rest, "definer")
        .map(|r| r.trim_start_matches(is_space))
        .and_then(|r| r.strip_prefix('='))
        .map(|r| r.trim_start_matches(is_space))
    {
        let after = value.trim_start_matches(|c| !is_space(c));
        if after.len() < value.len()
            && let Some(next) = spaced(after)
        {
            rest = next;
        }
    }
    if let Some(next) = keyword(rest, "temporary")
        .and_then(spaced)
        .or_else(|| keyword(rest, "temp").and_then(spaced))
    {
        rest = next;
    }
    ["trigger", "procedure", "function", "event"]
        .iter()
        .any(|word| {
            keyword(rest, word).is_some_and(|after| {
                !after
                    .bytes()
                    .next()
                    .is_some_and(|b| b.is_ascii_alphanumeric() || b == b'_')
            })
        })
}

/// Depth of `BEGIN … END` and `CASE … END` inside a compound `CREATE`.
#[derive(Default)]
struct Blocks {
    compound: Option<bool>,
    depth: usize,
}

impl Blocks {
    /// How many bytes of a word at `i` it took.
    fn step(&mut self, source: &str, i: usize) -> usize {
        let Some(c) = source.get(i..).and_then(|rest| rest.chars().next()) else {
            return 0;
        };
        if self.compound.is_none() && c != ';' && !is_space(c) {
            self.compound = Some(is_compound_create(&source[i..]));
        }
        if self.compound != Some(true) {
            return 0;
        }
        let Some(word) = word_at(source, i) else {
            return 0;
        };
        match word.as_str() {
            "begin" | "case" => self.depth += 1,
            "end"
                if !matches!(
                    next_word(source, i + 3).as_str(),
                    "if" | "loop" | "while" | "repeat"
                ) =>
            {
                self.depth = self.depth.saturating_sub(1);
            }
            _ => {}
        }
        word.len()
    }
}

/// A `DELIMITER <token>` line at line start `i`; `None` when it is ordinary SQL.
fn read_directive(source: &str, i: usize) -> Option<(String, usize)> {
    let bytes = source.as_bytes();
    let blank = |j: usize| matches!(bytes.get(j), Some(b' ' | b'\t'));
    let mut j = i;
    while blank(j) {
        j += 1;
    }
    if !source
        .get(j..j + 9)
        .is_some_and(|w| w.eq_ignore_ascii_case("delimiter"))
    {
        return None;
    }
    j += 9;
    if !blank(j) {
        return None;
    }
    while blank(j) {
        j += 1;
    }
    let delimiter = match bytes.get(j) {
        Some(q @ (b'\'' | b'"' | b'`')) => {
            let close = j + 1 + source[j + 1..].find(char::from(*q))?;
            if source[j + 1..]
                .find('\n')
                .is_some_and(|eol| j + 1 + eol < close)
            {
                return None;
            }
            let token = &source[j + 1..close];
            j = close + 1;
            token
        }
        _ => {
            let rest = &source[j..];
            let token = &rest[..rest.find(is_space).unwrap_or(rest.len())];
            j += token.len();
            token
        }
    };
    if delimiter.is_empty() || delimiter.contains('\\') {
        return None;
    }
    let end = source[j..]
        .find('\n')
        .map_or(source.len(), |eol| j + eol + 1);
    Some((delimiter.to_owned(), end))
}

/// Only white space and comments the server never runs; `/*!` and `/*M!` comments do run.
fn is_comment_only(text: &str, options: &LexOptions) -> bool {
    let mut i = 0;
    while let Some(c) = text[i..].chars().next() {
        if is_space(c) {
            i += c.len_utf8();
            continue;
        }
        let executable = text[i..].starts_with("/*!") || text[i..].starts_with("/*M!");
        match scan_span(text, i, options) {
            Some(span) if span.kind == SpanKind::LineComment => i = span.end,
            Some(span) if span.kind == SpanKind::BlockComment && !executable => i = span.end,
            _ => return false,
        }
    }
    true
}

struct Splitter<'a> {
    source: &'a str,
    options: LexOptions,
    start: usize,
    delimiter: String,
    script: Script,
}

impl Splitter<'_> {
    fn push(&mut self, end: usize) {
        let text = trim(&self.source[self.start..end]);
        if text.is_empty()
            || (self.options.delimiter_directive && is_comment_only(text, &self.options))
        {
            return;
        }
        self.script.statements.push(Statement {
            text: text.to_owned(),
            start: self.start,
            end,
            delimiter: (self.delimiter != ";").then(|| self.delimiter.clone()),
        });
    }
}

pub fn split_script(source: &str, options: &LexOptions) -> Script {
    let bytes = source.as_bytes();
    let n = bytes.len();
    let mut split = Splitter {
        source,
        options: *options,
        start: 0,
        delimiter: ";".to_owned(),
        script: Script::default(),
    };
    let mut blocks = Blocks::default();
    let mut i = 0;
    while i < n {
        if options.delimiter_directive
            && (i == 0 || bytes[i - 1] == b'\n')
            && let Some((delimiter, end)) = read_directive(source, i)
        {
            split.push(i);
            split.script.directives.push(Directive {
                start: i,
                end,
                delimiter: delimiter.clone(),
            });
            split.delimiter = delimiter;
            i = end;
            split.start = i;
            blocks = Blocks::default();
            continue;
        }
        let semicolon = split.delimiter == ";";
        if !semicolon && bytes[i..].starts_with(split.delimiter.as_bytes()) {
            split.push(i);
            i += split.delimiter.len();
            split.start = i;
            continue;
        }
        if let Some(span) = scan_span(source, i, options) {
            i = span.end;
            continue;
        }
        if options.compound_blocks && semicolon && source.is_char_boundary(i) {
            let taken = blocks.step(source, i);
            if taken > 0 {
                i += taken;
                continue;
            }
        }
        if semicolon && bytes[i] == b';' && blocks.depth == 0 {
            split.push(i);
            i += 1;
            split.start = i;
            blocks = Blocks::default();
            continue;
        }
        i += 1;
    }
    split.push(n);
    split.script
}

pub fn split_statements(source: &str, options: &LexOptions) -> Vec<Statement> {
    split_script(source, options).statements
}

/// Where a statement's trimmed text starts.
pub fn trimmed_start(source: &str, statement: &Statement) -> usize {
    let raw = &source[statement.start..statement.end];
    statement.start + raw.len() - raw.trim_start_matches(is_space).len()
}

/// The statement that holds `cursor`; the gap after a `;` belongs to the statement before it.
pub fn statement_at_offset<'a>(
    statements: &'a [Statement],
    source: &str,
    cursor: usize,
) -> Option<&'a Statement> {
    statements
        .iter()
        .enumerate()
        .find(|(i, _)| {
            let owned_end = statements
                .get(i + 1)
                .map_or(source.len(), |next| trimmed_start(source, next) - 1);
            cursor <= owned_end
        })
        .map(|(_, statement)| statement)
        .or_else(|| statements.last())
}

pub fn statement_at_cursor(source: &str, cursor: usize, options: &LexOptions) -> Option<Statement> {
    let statements = split_statements(source, options);
    statement_at_offset(&statements, source, cursor).cloned()
}
