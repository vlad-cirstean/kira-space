//! JSON as the Go app reads and writes it, and a printer that keeps every value's source text.

use serde_json::Value;

/// `raw` as text, with what Go's decoder accepts and `serde_json` refuses put right: a byte that is
/// not UTF-8 and a lone surrogate escape each become U+FFFD. Text that is not JSON stays not JSON.
pub fn go_readable(raw: &[u8]) -> String {
    let mut text = String::with_capacity(raw.len());
    for chunk in raw.utf8_chunks() {
        text.push_str(chunk.valid());
        // One per byte, as Go counts them.
        text.extend(chunk.invalid().iter().map(|_| char::REPLACEMENT_CHARACTER));
    }
    // A backslash stands only inside a string, so no string bounds are needed.
    let mut at = 0;
    while let Some(found) = text.get(at..).and_then(|rest| rest.find('\\')) {
        let escape = at + found;
        at = match unit(&text, escape) {
            Some(0xD800..=0xDBFF) if matches!(unit(&text, escape + 6), Some(0xDC00..=0xDFFF)) => {
                escape + 12
            }
            Some(0xD800..=0xDFFF) => {
                text.replace_range(escape..escape + 6, r"\ufffd");
                escape + 6
            }
            Some(_) => escape + 6,
            // Two characters, so that `\\u` is not read as an escape of its own.
            None => escape + 1 + text[escape + 1..].chars().next().map_or(0, char::len_utf8),
        };
    }
    text
}

/// The UTF-16 unit of a `\uXXXX` escape at `at`.
fn unit(text: &str, at: usize) -> Option<u16> {
    let escape = text.get(at..at + 6)?.strip_prefix(r"\u")?;
    let hex = escape.bytes().all(|b| b.is_ascii_hexdigit());
    hex.then(|| u16::from_str_radix(escape, 16).ok()).flatten()
}

/// `value` as compact text the way Go's `json.Marshal` writes it: keys sorted by bytes, HTML
/// characters and the two JavaScript line ends escaped.
pub fn go_text(value: &Value) -> String {
    match value {
        Value::Number(number) if number.is_f64() => go_number(number.as_f64().unwrap_or(0.0)),
        Value::Array(items) => {
            let items: Vec<_> = items.iter().map(go_text).collect();
            format!("[{}]", items.join(","))
        }
        Value::Object(map) => {
            let mut entries: Vec<_> = map.iter().collect();
            entries.sort_by(|a, b| a.0.cmp(b.0));
            let entries: Vec<_> = entries
                .into_iter()
                .map(|(k, v)| format!("{}:{}", go_text(&Value::String(k.clone())), go_text(v)))
                .collect();
            format!("{{{}}}", entries.join(","))
        }
        _ => value
            .to_string()
            .replace('&', "\\u0026")
            .replace('<', "\\u003c")
            .replace('>', "\\u003e")
            .replace('\u{2028}', "\\u2028")
            .replace('\u{2029}', "\\u2029"),
    }
}

/// Go's `encoding/json` number format for a finite number.
pub fn go_number(value: f64) -> String {
    let magnitude = value.abs();
    if magnitude != 0.0 && !(1e-6..1e21).contains(&magnitude) {
        let text = float_text(value, 0, 0);
        return text.replace("e-0", "e-");
    }
    format!("{value}")
}

/// `%e` when the decimal exponent is below `low` or at least `high`, else `%f`, both shortest.
pub fn float_text(value: f64, low: i32, high: i32) -> String {
    let scientific = format!("{value:e}");
    let (mantissa, exponent) = scientific.split_once('e').unwrap_or((&scientific, "0"));
    let exponent: i32 = exponent.parse().unwrap_or(0);
    if exponent < low || exponent >= high {
        let sign = if exponent < 0 { '-' } else { '+' };
        return format!("{mantissa}e{sign}{:02}", exponent.unsigned_abs());
    }
    format!("{value}")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Indented,
    Compact,
}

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

/// Why a text is not a JSON document.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Invalid {
    /// The byte where the first token that does not fit starts.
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
    fn item(&mut self, first: Token, close: Kind) -> Result<Token, Invalid> {
        if close != Kind::CloseObject {
            return Ok(first);
        }
        if first.kind != Kind::Text {
            return Err(Invalid::At(first.start));
        }
        let colon = self.next();
        if colon.kind != Kind::Colon {
            return Err(Invalid::At(colon.start));
        }
        Ok(self.next())
    }

    fn document(&mut self) -> Result<(), Invalid> {
        // The closer of each open container.
        let mut open: Vec<Kind> = Vec::new();
        let mut token = self.next();
        loop {
            let close = match token.kind {
                Kind::Text | Kind::Scalar => None,
                Kind::OpenObject => Some(Kind::CloseObject),
                Kind::OpenArray => Some(Kind::CloseArray),
                _ => return Err(Invalid::At(token.start)),
            };
            if let Some(close) = close {
                if open.len() >= MAX_DEPTH {
                    return Err(Invalid::TooDeep);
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
                        _ => Err(Invalid::At(end.start)),
                    };
                };
                let after = self.next();
                if after.kind == close {
                    open.pop();
                    continue;
                }
                if after.kind != Kind::Comma {
                    return Err(Invalid::At(after.start));
                }
                let first = self.next();
                token = self.item(first, close)?;
                break;
            }
        }
    }
}

/// Walks one document, handing each token to `sink` as far as it reads.
fn parse(text: &str, sink: impl FnMut(Token)) -> Result<(), Invalid> {
    Parser {
        bytes: text.as_bytes(),
        at: 0,
        sink,
    }
    .document()
}

/// Two spaces per level, in pieces.
pub fn spaces(depth: usize, out: &mut impl FnMut(&str)) {
    const SPACES: &str = "                                                                ";
    let mut left = depth * 2;
    while left > 0 {
        let take = left.min(SPACES.len());
        out(&SPACES[..take]);
        left -= take;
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
        spaces(self.depth, out);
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

/// Whether `text` is one JSON document.
pub fn scan(text: &str) -> Result<(), Invalid> {
    parse(text, |_| {})
}

/// `text` with the whitespace of `mode`, handed out in pieces. Only a text `scan` takes prints
/// whole.
pub fn print(text: &str, mode: Mode, out: &mut dyn FnMut(&str)) {
    let mut printer = Printer::new(text, mode);
    parse(text, |token| printer.token(token, &mut |piece| out(piece))).ok();
}

/// `text` indented by two spaces with values byte for byte, none when it is not JSON. No size
/// bound: a view that formats what a user pasted goes through `print`.
pub fn indent(text: &str) -> Option<String> {
    scan(text).ok()?;
    let mut out = String::new();
    print(text, Mode::Indented, &mut |piece| out.push_str(piece));
    Some(out)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn reads_what_go_reads() {
        for (given, want) in [
            (&br#""\ud83d""#[..], r#""\ufffd""#),
            (br#""\udc00x""#, r#""\ufffdx""#),
            (br#""\ud83d\ude00""#, r#""\ud83d\ude00""#),
            (br#""\ud83d\ud83d\ude00""#, r#""\ufffd\ud83d\ude00""#),
            (br#""\\ud83d\n""#, r#""\\ud83d\n""#),
            (b"\"a\xff\xfeb\"", "\"a\u{fffd}\u{fffd}b\""),
            (br#"{"cut":"\ud8"#, r#"{"cut":"\ud8"#),
            (br"\", r"\"),
        ] {
            assert_eq!(go_readable(given), want);
        }
    }

    #[test]
    fn writes_what_go_writes() {
        let value = json!({
            "b": 1e21,
            "a<": ["&>\u{2028}\u{2029}\u{8}\u{c}\u{1}\u{7f}", 1e-7, 1.5, 100.0, 12, true, null],
            "A": 0.0,
        });
        let want = "{\"A\":0,\"a\\u003c\":[\"\\u0026\\u003e\\u2028\\u2029\\b\\f\\u0001\u{7f}\",\
                    1e-7,1.5,100,12,true,null],\"b\":1e+21}";
        assert_eq!(go_text(&value), want);
        let text =
            json!("q\"b\\s <>&\u{2028}\u{2029}\0\t\n\u{b}\r\u{1b}\u{85}é漢\u{feff}😀\\u003c");
        let want = "\"q\\\"b\\\\s \\u003c\\u003e\\u0026\\u2028\\u2029\\u0000\\t\\n\\u000b\\r\\u001b\u{85}é漢\u{feff}😀\\\\u003c\"";
        assert_eq!(go_text(&text), want);
    }
}
