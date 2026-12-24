//! POSIX word splitting with `$'...'` quoting, the rules of the web app's `shlex` package. No crate
//! reads them: `shlex` for Rust has no ANSI C quotes and keeps `\` before a newline as a word.

/// Characters a backslash escapes inside `"..."`.
const DOUBLE_ESCAPABLE: [char; 2] = ['\\', '"'];

pub(super) fn split(text: &str) -> Result<Vec<String>, &'static str> {
    let mut words = Vec::new();
    let mut word: Option<String> = None;
    let mut quote: Option<char> = None;
    let mut dollar = false;
    let mut escaped = false;
    let mut after_dollar = false;
    let mut quoted_from = 0;

    for c in text.chars() {
        if escaped {
            escaped = false;
            // An escaped newline continues the line.
            if c != '\n' {
                let word = word.get_or_insert_default();
                if quote.is_some() {
                    // Kept whole, decoded when the quote closes.
                    word.push('\\');
                } else {
                    after_dollar = false;
                }
                word.push(c);
            }
            continue;
        }
        if c == '\\' && (quote.is_none() || dollar || quote == Some('"')) {
            escaped = true;
            continue;
        }
        if let Some(open) = quote {
            let word = word.get_or_insert_default();
            if c != open {
                word.push(c);
                continue;
            }
            if dollar && open == '\'' {
                let decoded = ansi_c(&word[quoted_from..]);
                word.replace_range(quoted_from.., &decoded);
            } else if open == '"' {
                let decoded = double_quoted(&word[quoted_from..]);
                word.replace_range(quoted_from.., &decoded);
            }
            quote = None;
            dollar = false;
            continue;
        }
        if c == '\'' || c == '"' {
            quote = Some(c);
            dollar = std::mem::take(&mut after_dollar);
            let word = word.get_or_insert_default();
            if dollar {
                word.pop();
            }
            quoted_from = word.len();
            continue;
        }
        after_dollar = c == '$';
        if matches!(c, ' ' | '\t' | '\r' | '\n') {
            words.extend(word.take());
            continue;
        }
        word.get_or_insert_default().push(c);
    }
    if quote.is_some() {
        return Err("Got EOF while in a quoted string");
    }
    if escaped {
        return Err("Got EOF while in an escape sequence");
    }
    words.extend(word);
    Ok(words)
}

fn double_quoted(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match chars.peek() {
            Some(&next) if c == '\\' && DOUBLE_ESCAPABLE.contains(&next) => {
                out.push(next);
                chars.next();
            }
            _ => out.push(c),
        }
    }
    out
}

/// Decodes over UTF-16 units: a copied command spells one emoji as two `\u` surrogates.
fn ansi_c(text: &str) -> String {
    let units: Vec<u16> = text.encode_utf16().collect();
    let mut out = Vec::with_capacity(units.len());
    let mut at = 0;
    while at < units.len() {
        let escape = (units[at] == u16::from(b'\\'))
            .then(|| ansi_escape(&units[at + 1..]))
            .flatten();
        match escape {
            Some((unit, used)) => {
                match unit {
                    Unit::One(unit) => out.push(unit),
                    Unit::Point(c) => out.extend_from_slice(c.encode_utf16(&mut [0; 2])),
                }
                at += 1 + used;
            }
            None => {
                out.push(units[at]);
                at += 1;
            }
        }
    }
    String::from_utf16_lossy(&out)
}

enum Unit {
    One(u16),
    Point(char),
}

/// The value of the escape that starts `rest` (after its backslash) and the units it takes.
fn ansi_escape(rest: &[u16]) -> Option<(Unit, usize)> {
    let first = *rest.first()?;
    let simple = |unit: u16| Some((Unit::One(unit), 1));
    // At most `max` digits of `radix` from `from`, their value and count.
    let digits = |from: usize, max: usize, radix: u32| {
        let mut value = 0u64;
        let count = rest[from..]
            .iter()
            .take(max)
            .map_while(|&u| char::from_u32(u.into()).and_then(|c| c.to_digit(radix)))
            .inspect(|&d| value = value * u64::from(radix) + u64::from(d))
            .count();
        (count > 0).then_some((value as u32, count))
    };
    match char::from_u32(first.into())? {
        '\\' | '\'' | '"' | '?' => simple(first),
        'a' => simple(0x07),
        'b' => simple(0x08),
        'e' | 'E' => simple(0x1b),
        'f' => simple(0x0c),
        'n' => simple(0x0a),
        'r' => simple(0x0d),
        't' => simple(0x09),
        'v' => simple(0x0b),
        '0'..='7' => digits(0, 3, 8).map(|(v, n)| (Unit::One((v & 0xff) as u16), n)),
        'x' => digits(1, 2, 16).map(|(v, n)| (Unit::One(v as u16), n + 1)),
        'u' => digits(1, 4, 16).map(|(v, n)| (Unit::One(v as u16), n + 1)),
        'U' => digits(1, 8, 16).map(|(v, n)| {
            let unit = match char::from_u32(v) {
                Some(c) => Unit::Point(c),
                None => Unit::One(v as u16),
            };
            (unit, n + 1)
        }),
        'c' => {
            let target = *rest.get(1)?;
            if matches!(target, 0x0a | 0x0d | 0x2028 | 0x2029) {
                return None;
            }
            let unit = match target {
                0x3f => 0x7f,
                0x40 => 0,
                _ => target & 31,
            };
            Some((Unit::One(unit), 2))
        }
        _ => None,
    }
}
