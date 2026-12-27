//! Mongo shell literals: validate and reindent. Literals keep their source text, so nothing is
//! re-serialised; a constructor call is one opaque literal.

use super::Mode;

/// Deeper than any real argument.
const MAX_DEPTH: usize = 200;

enum Value<'a> {
    Literal(&'a str),
    Object(Vec<(&'a str, Value<'a>)>),
    Array(Vec<Value<'a>>),
}

struct Scan<'a> {
    text: &'a str,
    at: usize,
    depth: usize,
}

/// The byte offset where the text stops reading as one literal.
type Failed = usize;

impl<'a> Scan<'a> {
    fn peek(&self) -> Option<u8> {
        self.text.as_bytes().get(self.at).copied()
    }

    fn skip_space(&mut self) {
        self.run(|b| b" \t\n\r".contains(&b));
    }

    fn eat(&mut self, byte: u8) -> bool {
        let found = self.peek() == Some(byte);
        self.at += usize::from(found);
        found
    }

    fn since(&self, start: usize) -> &'a str {
        &self.text[start..self.at]
    }

    fn string(&mut self) -> Result<&'a str, Failed> {
        let start = self.at;
        self.at = string_end(self.text, start).ok_or(self.text.len())?;
        Ok(self.since(start))
    }

    fn run(&mut self, keep: impl Fn(u8) -> bool) -> &'a str {
        let start = self.at;
        while self.peek().is_some_and(&keep) {
            self.at += 1;
        }
        self.since(start)
    }

    fn word(&mut self) -> &'a str {
        self.run(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'$')
    }

    /// From a constructor's name through its matching parenthesis.
    fn call(&mut self, start: usize) -> Result<&'a str, Failed> {
        let mut open = 0usize;
        while let Some(byte) = self.peek() {
            match byte {
                b'"' | b'\'' => {
                    self.string()?;
                    continue;
                }
                b'(' => open += 1,
                b')' => {
                    open = open.saturating_sub(1);
                    if open == 0 {
                        self.at += 1;
                        return Ok(self.since(start));
                    }
                }
                _ => {}
            }
            self.at += 1;
        }
        Err(self.text.len())
    }

    fn value(&mut self) -> Result<Value<'a>, Failed> {
        self.skip_space();
        let start = self.at;
        match self.peek() {
            Some(b'{') => self.container(b'}', Self::member).map(Value::Object),
            Some(b'[') => self.container(b']', Self::value).map(Value::Array),
            Some(b'"' | b'\'') => self.string().map(Value::Literal),
            Some(b'-' | b'0'..=b'9') => {
                self.at += 1;
                self.run(|b| b.is_ascii_digit() || b".eE+-".contains(&b));
                Ok(Value::Literal(self.since(start)))
            }
            Some(b) if b.is_ascii_alphabetic() || b == b'_' || b == b'$' => {
                let word = self.word();
                self.skip_space();
                if self.peek() == Some(b'(') {
                    self.call(start).map(Value::Literal)
                } else if matches!(word, "true" | "false" | "null" | "undefined") {
                    Ok(Value::Literal(word))
                } else {
                    Err(start)
                }
            }
            _ => Err(self.at),
        }
    }

    fn member(&mut self) -> Result<(&'a str, Value<'a>), Failed> {
        self.skip_space();
        let key = match self.peek() {
            Some(b'"' | b'\'') => self.string()?,
            Some(b) if b.is_ascii_alphabetic() || b == b'_' || b == b'$' => self.word(),
            _ => return Err(self.at),
        };
        self.skip_space();
        if !self.eat(b':') {
            return Err(self.at);
        }
        Ok((key, self.value()?))
    }

    /// Items up to `close`, a trailing comma allowed.
    fn container<T>(
        &mut self,
        close: u8,
        item: impl Fn(&mut Self) -> Result<T, Failed>,
    ) -> Result<Vec<T>, Failed> {
        self.at += 1;
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(self.at);
        }
        let mut items = Vec::new();
        loop {
            self.skip_space();
            if self.eat(close) {
                break;
            }
            items.push(item(self)?);
            self.skip_space();
            if !self.eat(b',') {
                if !self.eat(close) {
                    return Err(self.at);
                }
                break;
            }
        }
        self.depth -= 1;
        Ok(items)
    }
}

/// Past the closing quote of the string starting at `start`; `\` escapes.
pub fn string_end(text: &str, start: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let quote = *bytes.get(start)?;
    let mut i = start + 1;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => i += 2,
            b if b == quote => return Some(i + 1),
            _ => i += 1,
        }
    }
    None
}

fn parse(text: &str) -> Result<Value<'_>, Failed> {
    let mut scan = Scan {
        text,
        at: 0,
        depth: 0,
    };
    let value = scan.value()?;
    scan.skip_space();
    if scan.at == text.len() {
        Ok(value)
    } else {
        Err(scan.at)
    }
}

pub fn check(text: &str) -> Result<(), Failed> {
    parse(text).map(drop)
}

fn render(value: &Value<'_>, mode: Mode, depth: usize, out: &mut String) {
    let line = |out: &mut String, depth: usize| {
        if mode == Mode::Compact {
            return;
        }
        out.push('\n');
        for _ in 0..depth {
            out.push_str("  ");
        }
    };
    let (open, close, len) = match value {
        Value::Literal(raw) => return out.push_str(raw),
        Value::Object(members) => ('{', '}', members.len()),
        Value::Array(items) => ('[', ']', items.len()),
    };
    out.push(open);
    for i in 0..len {
        if i > 0 {
            out.push(',');
        }
        line(out, depth + 1);
        match value {
            Value::Object(members) => {
                let (key, member) = &members[i];
                push_key(out, key);
                out.push_str(match mode {
                    Mode::Indented => ": ",
                    Mode::Compact => ":",
                });
                render(member, mode, depth + 1, out);
            }
            Value::Array(items) => render(&items[i], mode, depth + 1, out),
            Value::Literal(_) => {}
        }
    }
    if len > 0 {
        line(out, depth);
    }
    out.push(close);
}

/// A key double quoted. Its escapes stay as typed; a bare `"` or control character gains one.
fn push_key(out: &mut String, key: &str) {
    let body = key
        .strip_prefix(['"', '\''])
        .and_then(|k| k.strip_suffix(['"', '\'']))
        .unwrap_or(key);
    out.push('"');
    let mut escaped = false;
    for c in body.chars() {
        if escaped {
            escaped = false;
        } else if c == '\\' {
            escaped = true;
        } else if c == '"' || c < ' ' {
            let quoted = serde_json::Value::from(c.to_string()).to_string();
            out.push_str(&quoted[1..quoted.len() - 1]);
            continue;
        }
        out.push(c);
    }
    out.push('"');
}

/// The byte offset where the text stops reading, when it does.
pub(super) fn reindent(text: &str, mode: Mode) -> Result<String, Failed> {
    let value = parse(text)?;
    let mut out = String::new();
    render(&value, mode, 0, &mut out);
    Ok(out)
}
