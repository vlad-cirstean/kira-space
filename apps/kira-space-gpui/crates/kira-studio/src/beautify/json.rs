//! Strict JSON by tokens, offsets as `jsonc-parser` reports them: the start of the first token that
//! does not fit.

use kira_i18n::messages::catalog::studio;

use super::{Mode, bounded, indent, reason, shown_offset};
use crate::sql::Reason;

/// Past any real document.
const MAX_DEPTH: usize = 10_000;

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

struct Parser<'a, S> {
    bytes: &'a [u8],
    at: usize,
    sink: S,
}

impl<S: FnMut(Token)> Parser<'_, S> {
    fn next(&mut self) -> Token {
        let token = next_token(self.bytes, self.at);
        self.at = token.end;
        if token.kind != Kind::End {
            (self.sink)(token);
        }
        token
    }

    /// A member's value token, past its key and colon when `close` ends an object.
    fn item(&mut self, first: Token, close: Kind) -> Result<Token, Failed> {
        if close != Kind::CloseObject {
            return Ok(first);
        }
        if first.kind != Kind::Text {
            return Err(Failed::At(first.start));
        }
        let colon = self.next();
        if colon.kind != Kind::Colon {
            return Err(Failed::At(colon.start));
        }
        Ok(self.next())
    }

    fn document(&mut self) -> Result<(), Failed> {
        // The closer of each open container.
        let mut open: Vec<Kind> = Vec::new();
        let mut token = self.next();
        loop {
            let close = match token.kind {
                Kind::Text | Kind::Scalar => None,
                Kind::OpenObject => Some(Kind::CloseObject),
                Kind::OpenArray => Some(Kind::CloseArray),
                _ => return Err(Failed::At(token.start)),
            };
            if let Some(close) = close {
                if open.len() >= MAX_DEPTH {
                    return Err(Failed::TooDeep);
                }
                let first = self.next();
                if first.kind != close {
                    open.push(close);
                    token = self.item(first, close)?;
                    continue;
                }
            }
            // A value ended: close what it completes, then read the next one.
            loop {
                let Some(&close) = open.last() else {
                    let end = self.next();
                    return match end.kind {
                        Kind::End => Ok(()),
                        _ => Err(Failed::At(end.start)),
                    };
                };
                let after = self.next();
                if after.kind == close {
                    open.pop();
                    continue;
                }
                if after.kind != Kind::Comma {
                    return Err(Failed::At(after.start));
                }
                let first = self.next();
                token = self.item(first, close)?;
                break;
            }
        }
    }
}

/// Walks one document, handing each token to `sink` as far as it reads.
fn parse(text: &str, sink: impl FnMut(Token)) -> Result<(), Failed> {
    Parser {
        bytes: text.as_bytes(),
        at: 0,
        sink,
    }
    .document()
}

/// The app's one "is this JSON": the error is the offset to show, none when nesting is too deep.
pub fn scan_json(text: &str) -> Result<(), Option<usize>> {
    match parse(text, |_| {}) {
        Ok(()) => Ok(()),
        Err(Failed::At(at)) => Err(Some(shown_offset(text, at))),
        Err(Failed::TooDeep) => Err(None),
    }
}

/// Writes tokens out with the whitespace of `mode`.
struct Printer<'a> {
    text: &'a str,
    mode: Mode,
    eol: &'static str,
    depth: usize,
    /// The last token opened a container.
    open: bool,
}

impl<'a> Printer<'a> {
    fn new(text: &'a str, mode: Mode) -> Self {
        // The first line break of the input decides the output's.
        let eol = match text.find(['\r', '\n']).map(|at| &text[at..]) {
            Some(rest) if rest.starts_with("\r\n") => "\r\n",
            Some(rest) if rest.starts_with('\r') => "\r",
            _ => "\n",
        };
        Self {
            text,
            mode,
            eol,
            depth: 0,
            open: false,
        }
    }

    fn line(&self, out: &mut impl FnMut(&str)) {
        out(self.eol);
        indent(self.depth, out);
    }

    fn token(&mut self, token: Token, out: &mut impl FnMut(&str)) {
        let closing = matches!(token.kind, Kind::CloseObject | Kind::CloseArray);
        if self.mode == Mode::Indented {
            if closing {
                self.depth = self.depth.saturating_sub(1);
            }
            // An empty container stays on one line.
            if self.open != closing {
                self.line(out);
            }
        }
        out(&self.text[token.start..token.end]);
        self.open = matches!(token.kind, Kind::OpenObject | Kind::OpenArray);
        if self.mode == Mode::Indented {
            self.depth += usize::from(self.open);
            match token.kind {
                Kind::Colon => out(" "),
                Kind::Comma => self.line(out),
                _ => {}
            }
        }
    }
}

pub fn json(text: &str, mode: Mode) -> Result<String, Reason> {
    parse(text, |_| {}).map_err(|failed| match failed {
        Failed::At(at) => reason(
            studio::BEAUTIFY_INVALID_JSON_ERROR,
            &[("offset", &shown_offset(text, at).to_string())],
        ),
        Failed::TooDeep => reason(studio::BEAUTIFY_NESTED_TOO_DEEP_ERROR, &[]),
    })?;
    bounded(|out| {
        let mut printer = Printer::new(text, mode);
        parse(text, |token| printer.token(token, &mut |piece| out(piece))).ok();
    })
}

/// JSON re-indented with values byte for byte, none when it is not JSON.
pub fn indent_json(text: &str) -> Option<String> {
    json(text, Mode::Indented).ok()
}

/// `indent_json`, or the text itself when it is not JSON.
pub fn pretty_json(text: &str) -> String {
    indent_json(text).unwrap_or_else(|| text.to_owned())
}
