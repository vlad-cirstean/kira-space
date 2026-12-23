//! File path candidates in terminal text, the web renderer's rules: the backend decides whether a
//! candidate is openable. A path plus an optional position (`:L`, `:L:C`, `#LL`, `(L,C)`,
//! Python's `", line L`), quoted spans, `\ ` escapes and `file://`. Not supported: Windows paths,
//! bare names without `/` or extension, `~user`.

use std::sync::LazyLock;

use regex::Regex;

const MAX_MATCHES_PER_LINE: usize = 20;
const MAX_PATH_LEN: usize = 1024;
const MAX_POSITION_DIGITS: usize = 7;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PathMatch {
    /// Byte offsets of the matched text.
    pub start: usize,
    pub end: usize,
    pub path: String,
    pub line: Option<i64>,
    pub col: Option<i64>,
}

struct Patterns {
    colon: Regex,
    hash: Regex,
    paren: Regex,
    python: Regex,
    extension: Regex,
}

static PATTERNS: LazyLock<Option<Patterns>> = LazyLock::new(|| {
    Some(Patterns {
        colon: Regex::new(r"^(.*?):(\d+)(?::(\d+))?(?:-(\d+))?$").ok()?,
        hash: Regex::new(r"^(.*?)#L(\d+)(?:C(\d+))?(?:-L?(\d+)(?:C\d+)?)?$").ok()?,
        paren: Regex::new(r"^\((\d+)(?:,\s*(\d+))?\)").ok()?,
        python: Regex::new(r#"^["'`], line (\d+)"#).ok()?,
        extension: Regex::new(r"\.[A-Za-z0-9]{1,10}$").ok()?,
    })
});

/// Whitespace, ASCII quotes and brackets, box drawing, blocks and shapes, curly quotes,
/// guillemets, ellipsis, and the framing glyphs of Claude Code.
fn breaks(c: char) -> bool {
    c.is_whitespace()
        || matches!(
            c,
            '\'' | '"'
                | '`'
                | '('
                | ')'
                | '<'
                | '>'
                | '['
                | ']'
                | '{'
                | '}'
                | ','
                | ';'
                | '|'
                | '\u{2500}'..='\u{25ff}'
                | '\u{2018}'..='\u{201f}'
                | '\u{ab}'
                | '\u{bb}'
                | '\u{2026}'
                | '\u{23bf}'
                | '\u{23fa}'
        )
}

fn position(digits: &str) -> Option<i64> {
    if digits.len() > MAX_POSITION_DIGITS {
        return None;
    }
    digits.parse::<i64>().ok().filter(|n| *n > 0)
}

fn qualifies(path: &str, patterns: &Patterns) -> bool {
    if path.is_empty() || path.len() > MAX_PATH_LEN {
        return false;
    }
    if path.chars().all(|c| c == '.') || path.starts_with('-') || path.contains("://") {
        return false;
    }
    path.contains('/') || patterns.extension.is_match(path)
}

fn percent_decode(text: &str) -> Option<String> {
    let mut out = Vec::with_capacity(text.len());
    let mut bytes = text.bytes();
    while let Some(byte) = bytes.next() {
        if byte == b'%' {
            let high = char::from(bytes.next()?).to_digit(16)?;
            let low = char::from(bytes.next()?).to_digit(16)?;
            out.push(u8::try_from(high * 16 + low).ok()?);
        } else {
            out.push(byte);
        }
    }
    String::from_utf8(out).ok()
}

fn file_url_path(url: &str) -> Option<String> {
    let rest = url.strip_prefix("file://")?;
    let rest = match rest.strip_prefix("localhost") {
        Some(after) if after.starts_with('/') => after,
        _ => rest,
    };
    if !rest.starts_with('/') {
        return None;
    }
    percent_decode(rest)
}

fn parse(raw: &str, start: usize, patterns: &Patterns) -> Option<PathMatch> {
    let token = raw.trim_end_matches(['.', ',', ':', ';', '!', '?', '\u{2026}']);
    let (mut raw_path, mut line, mut col) = (token, None, None);
    let mut end = start + token.len();
    let found = patterns
        .hash
        .captures(token)
        .or_else(|| patterns.colon.captures(token));
    if let Some(found) = found {
        raw_path = found.get(1).map_or("", |m| m.as_str());
        let row = found.get(2).and_then(|m| position(m.as_str()));
        let column = found.get(3).map(|m| position(m.as_str()));
        match (row, column) {
            (Some(row), None) => line = Some(row),
            (Some(row), Some(Some(column))) => (line, col) = (Some(row), Some(column)),
            _ => end = start + raw_path.len(),
        }
    }
    let path = if raw_path.starts_with("file://") {
        file_url_path(&raw_path.replace("\\ ", " "))?
    } else {
        raw_path.replace("\\ ", " ")
    };
    qualifies(&path, patterns).then_some(PathMatch {
        start,
        end,
        path,
        line,
        col,
    })
}

/// A position written after the path: tsc `(12,5)`, Python `", line 12`.
fn trailing_position(mut found: PathMatch, text: &str, patterns: &Patterns) -> PathMatch {
    if found.line.is_some() {
        return found;
    }
    let tail = &text[found.end..];
    if let Some(paren) = patterns.paren.captures(tail) {
        let row = paren.get(1).and_then(|m| position(m.as_str()));
        let column = paren.get(2).map(|m| position(m.as_str()));
        if let (Some(row), false) = (row, matches!(column, Some(None))) {
            found.end += paren.get(0).map_or(0, |m| m.len());
            found.line = Some(row);
            found.col = column.flatten();
        }
        return found;
    }
    found.line = patterns
        .python
        .captures(tail)
        .and_then(|c| c.get(1))
        .and_then(|m| position(m.as_str()));
    found
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// A quote opens a span only after a non-word char and closes before one, so `don't ... it's`
/// stays two plain breaks.
fn quoted_span(
    text: &str,
    at: usize,
    quote: char,
    patterns: &Patterns,
) -> Option<(PathMatch, usize)> {
    if text[..at].chars().next_back().is_some_and(is_word) {
        return None;
    }
    let open = at + quote.len_utf8();
    let close = open + text[open..].find(quote)?;
    let after = close + quote.len_utf8();
    if close - at > MAX_PATH_LEN + 1 || text[after..].chars().next().is_some_and(is_word) {
        return None;
    }
    let content = &text[open..close];
    if !content.contains(' ') {
        return None;
    }
    let found = parse(content, open, patterns)?;
    Some((trailing_position(found, text, patterns), after))
}

pub(crate) fn find_file_paths(text: &str) -> Vec<PathMatch> {
    let mut out = Vec::new();
    let Some(patterns) = PATTERNS.as_ref() else {
        return out;
    };
    let (mut span_start, mut i) = (0, 0);
    while i < text.len() && out.len() < MAX_MATCHES_PER_LINE {
        let Some(c) = text[i..].chars().next() else {
            break;
        };
        if c.is_whitespace() {
            i += c.len_utf8();
            span_start = i;
            continue;
        }
        if matches!(c, '\'' | '"' | '`')
            && let Some((found, next)) = quoted_span(text, i, c, patterns)
        {
            out.push(found);
            i = next;
            continue;
        }
        if breaks(c) {
            i += c.len_utf8();
            continue;
        }
        let mut j = i;
        while let Some(c) = text[j..].chars().next() {
            if c == '\\' && text[j + 1..].starts_with(' ') {
                j += 2;
            } else if breaks(c) {
                break;
            } else {
                j += c.len_utf8();
            }
        }
        let raw = &text[i..j];
        // A token cut out of a web link (`https://h/a,b/c.go` splits at the comma) is not a path.
        if (raw.starts_with("file://") || !text[span_start..i].contains("://"))
            && let Some(found) = parse(raw, i, patterns)
        {
            out.push(trailing_position(found, text, patterns));
        }
        i = j;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::find_file_paths;

    type Found<'a> = (&'a str, Option<i64>, Option<i64>, &'a str);

    fn check(text: &str, want: &[Found<'_>]) {
        let found = find_file_paths(text);
        let got: Vec<Found<'_>> = found
            .iter()
            .map(|m| (m.path.as_str(), m.line, m.col, &text[m.start..m.end]))
            .collect();
        assert_eq!(got, want, "{text:?}");
    }

    /// The web parser's cases, one per interacting rule.
    #[test]
    fn breaks_punctuation_positions_and_qualification() {
        check("see src/a.go now", &[("src/a.go", None, None, "src/a.go")]);
        check(
            "src/a.go:12:5: error",
            &[("src/a.go", Some(12), Some(5), "src/a.go:12:5")],
        );
        check("a.go:3:0", &[("a.go", None, None, "a.go")]);
        check(
            "src/a.go:12-30",
            &[("src/a.go", Some(12), None, "src/a.go:12-30")],
        );
        check(
            "src/a.go#L12C5",
            &[("src/a.go", Some(12), Some(5), "src/a.go#L12C5")],
        );
        check(
            "src/a.ts(12,5): error",
            &[("src/a.ts", Some(12), Some(5), "src/a.ts(12,5)")],
        );
        check(
            "File \"/abs/x.py\", line 12",
            &[("/abs/x.py", Some(12), None, "/abs/x.py")],
        );
        check(
            "'My Docs/a.ts:3'",
            &[("My Docs/a.ts", Some(3), None, "My Docs/a.ts:3")],
        );
        check(
            "don't open src/a.go and it's",
            &[("src/a.go", None, None, "src/a.go")],
        );
        check(
            "My\\ Docs/a.ts",
            &[("My Docs/a.ts", None, None, "My\\ Docs/a.ts")],
        );
        check(
            "file:///abs/a%20b.ts",
            &[("/abs/a b.ts", None, None, "file:///abs/a%20b.ts")],
        );
        check("file://host/abs/a.ts", &[]);
        check(
            "\u{2502}src/a.go\u{2026}",
            &[("src/a.go", None, None, "src/a.go")],
        );
        check("-flag/x.go --out=a/b.go 12:30:45 ..", &[]);
        check(
            "Makefile bin/Makefile",
            &[("bin/Makefile", None, None, "bin/Makefile")],
        );
        check("https://h/a,b/c.go", &[]);
    }
}
