/// How one dialect reads comments, quotes and block bodies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LexOptions {
    /// A backslash escapes the next character in a quoted run.
    pub backslash_escapes: bool,
    /// `$$…$$` and `$tag$…$tag$` open a string.
    pub dollar_quoting: bool,
    /// `#` starts a line comment.
    pub hash_comments: bool,
    /// `//` starts a line comment: the Mongo shell.
    pub slash_comments: bool,
    pub nested_block_comments: bool,
    /// `[name]` is an identifier; `]]` escapes `]`.
    pub bracket_identifiers: bool,
    /// `E'…'` honours backslashes whatever `backslash_escapes` says.
    pub postgres_escape_strings: bool,
    /// A `CREATE` of a trigger or routine holds a `BEGIN … END` body with its own `;`.
    pub compound_blocks: bool,
    /// The client `DELIMITER <token>` line.
    pub delimiter_directive: bool,
}

impl Default for LexOptions {
    fn default() -> Self {
        Self {
            backslash_escapes: true,
            dollar_quoting: true,
            hash_comments: false,
            slash_comments: false,
            nested_block_comments: false,
            bracket_identifiers: false,
            postgres_escape_strings: false,
            compound_blocks: false,
            delimiter_directive: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpanKind {
    LineComment,
    BlockComment,
    /// With the quote character that opened it.
    Quote(u8),
    DollarQuote,
    BracketIdent,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub kind: SpanKind,
    pub start: usize,
    /// One past the closing delimiter, or the source length when unterminated.
    pub end: usize,
    pub closed: bool,
}

fn line_comment(source: &[u8], i: usize, opener: usize) -> Span {
    let from = (i + opener).min(source.len());
    let end = source[from..]
        .iter()
        .position(|b| *b == b'\n')
        .map_or(source.len(), |at| from + at);
    Span {
        kind: SpanKind::LineComment,
        start: i,
        end,
        closed: true,
    }
}

fn block_comment(source: &[u8], i: usize, nested: bool) -> Span {
    let n = source.len();
    let (mut depth, mut j) = (1usize, i + 2);
    while j < n && depth > 0 {
        if nested && source[j..].starts_with(b"/*") {
            depth += 1;
            j += 2;
        } else if source[j..].starts_with(b"*/") {
            depth -= 1;
            j += 2;
        } else {
            j += 1;
        }
    }
    let closed = depth == 0;
    Span {
        kind: SpanKind::BlockComment,
        start: i,
        end: if closed { j } else { n },
        closed,
    }
}

fn bracket_ident(source: &[u8], i: usize) -> Span {
    let n = source.len();
    let (mut j, mut closed) = (i + 1, false);
    while j < n {
        if source[j] == b']' {
            if source.get(j + 1) == Some(&b']') {
                j += 2;
                continue;
            }
            j += 1;
            closed = true;
            break;
        }
        j += 1;
    }
    Span {
        kind: SpanKind::BracketIdent,
        start: i,
        end: j,
        closed,
    }
}

fn quoted(source: &[u8], i: usize, quote: u8, backslash: bool) -> Span {
    let n = source.len();
    let (mut j, mut closed) = (i + 1, false);
    while j < n {
        if backslash && source[j] == b'\\' {
            j += 2;
            continue;
        }
        if source[j] == quote {
            if source.get(j + 1) == Some(&quote) {
                j += 2;
                continue;
            }
            j += 1;
            closed = true;
            break;
        }
        j += 1;
    }
    Span {
        kind: SpanKind::Quote(quote),
        start: i,
        end: j.min(n),
        closed,
    }
}

fn dollar_quote(source: &str, i: usize) -> Option<Span> {
    let bytes = source.as_bytes();
    let mut j = i + 1;
    if bytes
        .get(j)
        .is_some_and(|b| b.is_ascii_alphabetic() || *b == b'_')
    {
        while bytes.get(j).is_some_and(|b| is_ident_char(*b)) {
            j += 1;
        }
    }
    if bytes.get(j) != Some(&b'$') {
        return None;
    }
    let tag = &source[i..=j];
    let (end, closed) = match source[j + 1..].find(tag) {
        Some(at) => (j + 1 + at + tag.len(), true),
        None => (source.len(), false),
    };
    Some(Span {
        kind: SpanKind::DollarQuote,
        start: i,
        end,
        closed,
    })
}

fn is_ident_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// The comment, quoted run or dollar string that starts at byte `i`.
pub fn scan_span(source: &str, i: usize, options: &LexOptions) -> Option<Span> {
    let bytes = source.as_bytes();
    let c = *bytes.get(i)?;
    let next = bytes.get(i + 1).copied();
    let before = |back: usize| i.checked_sub(back).map(|at| bytes[at]);
    match c {
        b'-' if next == Some(b'-') => Some(line_comment(bytes, i, 2)),
        b'#' if options.hash_comments => Some(line_comment(bytes, i, 1)),
        b'/' if next == Some(b'*') => Some(block_comment(bytes, i, options.nested_block_comments)),
        b'/' if options.slash_comments && next == Some(b'/') => Some(line_comment(bytes, i, 2)),
        b'\'' | b'"' | b'`' => {
            // An `E` that ends a longer name is no escape-string prefix.
            let escape_string = c == b'\''
                && options.postgres_escape_strings
                && matches!(before(1), Some(b'E' | b'e'))
                && !before(2).is_some_and(is_ident_char);
            Some(quoted(
                bytes,
                i,
                c,
                escape_string || options.backslash_escapes,
            ))
        }
        b'[' if options.bracket_identifiers => Some(bracket_ident(bytes, i)),
        b'$' if options.dollar_quoting && !before(1).is_some_and(is_ident_char) => {
            dollar_quote(source, i)
        }
        _ => None,
    }
}
