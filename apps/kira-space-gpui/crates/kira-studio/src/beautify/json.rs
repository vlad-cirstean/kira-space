//! Strict JSON by tokens, offsets as `jsonc-parser` reports them: the start of the first token that
//! does not fit.

use kira_i18n::messages::catalog::studio;

use super::{Mode, reason, shown_offset};
use crate::sql::Reason;

/// Past any real document.
const MAX_DEPTH: usize = 1000;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    OpenObject,
    CloseObject,
    OpenArray,
    CloseArray,
    Colon,
    Comma,
    Text,
    Scalar,
    End,
    Bad,
}

#[derive(Clone, Copy)]
struct Token {
    kind: Kind,
    start: usize,
    end: usize,
}

enum Failed {
    At(usize),
    TooDeep,
}

fn string_token(bytes: &[u8], start: usize) -> (Kind, usize) {
    let mut at = start + 1;
    let mut kind = Kind::Text;
    while let Some(&byte) = bytes.get(at) {
        at += 1;
        match byte {
            b'"' => return (kind, at),
            b'\\' => {
                match bytes.get(at) {
                    Some(b'"' | b'\\' | b'/' | b'b' | b'f' | b'n' | b'r' | b't') => {}
                    Some(b'u')
                        if bytes
                            .get(at + 1..at + 5)
                            .is_some_and(|hex| hex.iter().all(u8::is_ascii_hexdigit)) => {}
                    _ => kind = Kind::Bad,
                }
                at += 1;
            }
            0..0x20 => kind = Kind::Bad,
            _ => {}
        }
    }
    (Kind::Bad, bytes.len())
}

fn digits(bytes: &[u8], mut at: usize) -> usize {
    while bytes.get(at).is_some_and(u8::is_ascii_digit) {
        at += 1;
    }
    at
}

fn number_token(bytes: &[u8], start: usize) -> (Kind, usize) {
    let mut at = start + usize::from(bytes[start] == b'-');
    match bytes.get(at) {
        Some(b'0') => at += 1,
        Some(b'1'..=b'9') => at = digits(bytes, at),
        _ => return (Kind::Bad, at),
    }
    if bytes.get(at) == Some(&b'.') {
        let end = digits(bytes, at + 1);
        if end == at + 1 {
            return (Kind::Bad, end);
        }
        at = end;
    }
    if matches!(bytes.get(at), Some(b'e' | b'E')) {
        let from = at + 1 + usize::from(matches!(bytes.get(at + 1), Some(b'+' | b'-')));
        let end = digits(bytes, from);
        if end == from {
            return (Kind::Bad, end);
        }
        at = end;
    }
    (Kind::Scalar, at)
}

fn next_token(bytes: &[u8], mut at: usize) -> Token {
    while matches!(bytes.get(at), Some(b' ' | b'\t' | b'\n' | b'\r')) {
        at += 1;
    }
    let (kind, end) = match bytes.get(at) {
        None => (Kind::End, at),
        Some(b'{') => (Kind::OpenObject, at + 1),
        Some(b'}') => (Kind::CloseObject, at + 1),
        Some(b'[') => (Kind::OpenArray, at + 1),
        Some(b']') => (Kind::CloseArray, at + 1),
        Some(b':') => (Kind::Colon, at + 1),
        Some(b',') => (Kind::Comma, at + 1),
        Some(b'"') => string_token(bytes, at),
        Some(b'-' | b'0'..=b'9') => number_token(bytes, at),
        Some(_) => {
            let rest = &bytes[at..];
            match [&b"true"[..], b"false", b"null"].into_iter().find(|word| {
                rest.starts_with(word)
                    && rest
                        .get(word.len())
                        .is_none_or(|b| b" \t\n\r{}[]\":,/".contains(b))
            }) {
                Some(word) => (Kind::Scalar, at + word.len()),
                None => (Kind::Bad, at + 1),
            }
        }
    };
    Token {
        kind,
        start: at,
        end,
    }
}

struct Parser<'a> {
    bytes: &'a [u8],
    tokens: Vec<Token>,
}

impl Parser<'_> {
    fn next(&mut self) -> Token {
        let from = self.tokens.last().map_or(0, |token| token.end);
        let token = next_token(self.bytes, from);
        self.tokens.push(token);
        token
    }

    fn value(&mut self, token: Token, depth: usize) -> Result<(), Failed> {
        let close = match token.kind {
            Kind::Text | Kind::Scalar => return Ok(()),
            Kind::OpenObject => Kind::CloseObject,
            Kind::OpenArray => Kind::CloseArray,
            _ => return Err(Failed::At(token.start)),
        };
        if depth >= MAX_DEPTH {
            return Err(Failed::TooDeep);
        }
        let mut item = self.next();
        if item.kind == close {
            return Ok(());
        }
        loop {
            if close == Kind::CloseObject {
                if item.kind != Kind::Text {
                    return Err(Failed::At(item.start));
                }
                let colon = self.next();
                if colon.kind != Kind::Colon {
                    return Err(Failed::At(colon.start));
                }
                item = self.next();
            }
            self.value(item, depth + 1)?;
            let after = self.next();
            if after.kind == close {
                return Ok(());
            }
            if after.kind != Kind::Comma {
                return Err(Failed::At(after.start));
            }
            item = self.next();
        }
    }
}

/// The tokens of one valid document, without the closing end token.
fn parse(text: &str) -> Result<Vec<Token>, Failed> {
    let mut parser = Parser {
        bytes: text.as_bytes(),
        tokens: Vec::new(),
    };
    let first = parser.next();
    parser.value(first, 0)?;
    let end = parser.next();
    if end.kind != Kind::End {
        return Err(Failed::At(end.start));
    }
    parser.tokens.pop();
    Ok(parser.tokens)
}

/// The app's one "is this JSON": the error is the offset to show, none when nesting is too deep.
pub fn scan_json(text: &str) -> Result<(), Option<usize>> {
    match parse(text) {
        Ok(_) => Ok(()),
        Err(Failed::At(at)) => Err(Some(shown_offset(text, at))),
        Err(Failed::TooDeep) => Err(None),
    }
}

pub fn json(text: &str, mode: Mode) -> Result<String, Reason> {
    let tokens = parse(text).map_err(|failed| match failed {
        Failed::At(at) => reason(
            studio::BEAUTIFY_INVALID_JSON_ERROR,
            &[("offset", &shown_offset(text, at).to_string())],
        ),
        Failed::TooDeep => reason(studio::BEAUTIFY_NESTED_TOO_DEEP_ERROR, &[]),
    })?;
    let mut out = String::with_capacity(text.len());
    let mut depth = 0usize;
    // The first line break of the input decides the output's.
    let eol = match text.find(['\r', '\n']).map(|at| &text[at..]) {
        Some(rest) if rest.starts_with("\r\n") => "\r\n",
        Some(rest) if rest.starts_with('\r') => "\r",
        _ => "\n",
    };
    let line = |out: &mut String, depth: usize| {
        out.push_str(eol);
        out.extend(std::iter::repeat_n("  ", depth));
    };
    let mut open = false;
    for token in tokens {
        let closing = matches!(token.kind, Kind::CloseObject | Kind::CloseArray);
        if mode == Mode::Indented {
            if closing {
                depth = depth.saturating_sub(1);
            }
            // An empty container stays on one line.
            if open != closing {
                line(&mut out, depth);
            }
        }
        out.push_str(&text[token.start..token.end]);
        open = matches!(token.kind, Kind::OpenObject | Kind::OpenArray);
        if mode == Mode::Indented {
            depth += usize::from(open);
            match token.kind {
                Kind::Colon => out.push(' '),
                Kind::Comma => line(&mut out, depth),
                _ => {}
            }
        }
    }
    Ok(out)
}

/// JSON re-indented with values byte for byte, none when it is not JSON.
pub fn indent_json(text: &str) -> Option<String> {
    json(text, Mode::Indented).ok()
}

/// `indent_json`, or the text itself when it is not JSON.
pub fn pretty_json(text: &str) -> String {
    indent_json(text).unwrap_or_else(|| text.to_owned())
}
