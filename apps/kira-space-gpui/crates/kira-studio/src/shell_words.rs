//! Shell word splitting with the quoting rules of the web's `shlex` package: single quotes are
//! literal, double quotes escape only `\` and `"`, `$'..'` takes the ANSI C escapes.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unterminated {
    Quote,
    Escape,
}

/// An open quote and where its text starts in the word.
#[derive(Clone, Copy)]
struct Open {
    quote: char,
    dollar: bool,
    at: usize,
}

/// The web's `shlex` `quote`: unchanged when nothing needs it, else single quotes with every run of
/// single quotes double quoted.
pub fn quote(word: &str) -> String {
    if word.is_empty() {
        return "''".to_owned();
    }
    let safe = |c: char| c.is_ascii_alphanumeric() || "_@%-+=:,./".contains(c);
    if word.chars().all(safe) {
        return word.to_owned();
    }
    let mut out = String::from("'");
    let mut quotes = 0;
    for c in word.chars() {
        if c == '\'' {
            quotes += 1;
            continue;
        }
        if quotes > 0 {
            out.push_str(&format!("'\"{}\"'", "'".repeat(quotes)));
            quotes = 0;
        }
        out.push(c);
    }
    if quotes > 0 {
        out.push_str(&format!("'\"{}\"'", "'".repeat(quotes)));
    }
    out.push('\'');
    let out = out.strip_prefix("''").unwrap_or(&out);
    out.strip_suffix("''").unwrap_or(out).to_owned()
}

pub fn split(text: &str) -> Result<Vec<String>, Unterminated> {
    let mut words = Vec::new();
    let mut word: Option<String> = None;
    let mut open: Option<Open> = None;
    let mut escaped = false;
    let mut after_dollar = false;
    for c in text.chars() {
        if escaped {
            escaped = false;
            // An escaped newline continues the line.
            if c == '\n' {
                continue;
            }
            let word = word.get_or_insert_default();
            // Quoted escapes are read when the quote closes.
            if open.is_some() {
                word.push('\\');
            } else {
                after_dollar = false;
            }
            word.push(c);
            continue;
        }
        if c == '\\' && open.is_none_or(|o| o.dollar || o.quote == '"') {
            escaped = true;
            continue;
        }
        if let Some(held) = open {
            let word = word.get_or_insert_default();
            if c == held.quote {
                let body = word.split_off(held.at);
                word.push_str(&unescape(&body, held));
                open = None;
            } else {
                word.push(c);
            }
            continue;
        }
        if c == '\'' || c == '"' {
            let word = word.get_or_insert_default();
            let dollar = std::mem::take(&mut after_dollar);
            if dollar {
                word.pop();
            }
            open = Some(Open {
                quote: c,
                dollar,
                at: word.len(),
            });
            continue;
        }
        after_dollar = c == '$';
        if matches!(c, ' ' | '\t' | '\r' | '\n') {
            words.extend(word.take());
        } else {
            word.get_or_insert_default().push(c);
        }
    }
    if open.is_some() {
        return Err(Unterminated::Quote);
    }
    if escaped {
        return Err(Unterminated::Escape);
    }
    words.extend(word);
    Ok(words)
}

fn unescape(body: &str, open: Open) -> String {
    match open.quote {
        '\'' if open.dollar => ansi_c(body),
        '"' => double_quoted(body),
        _ => body.to_owned(),
    }
}

/// Inside `"..."` a backslash escapes only `\` and `"`.
fn double_quoted(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match chars.peek() {
            Some(&next) if c == '\\' && matches!(next, '\\' | '"') => {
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

/// Cuts `argv` at its first bare shell operator, which ends the command, and returns it. A quoted
/// operator is inside its word and stays.
pub fn cut_at_operator(argv: &mut Vec<String>) -> Option<String> {
    const OPERATORS: [&str; 9] = ["|", "||", "&", "&&", ";", ">", ">>", "<", "#"];
    let at = argv.iter().position(|w| OPERATORS.contains(&w.as_str()))?;
    argv.drain(at..).next()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quoting_rules() {
        let words = |text: &str| split(text).unwrap();
        assert_eq!(
            words(r#"a  'b c' "d\"e\f" g\ h"#),
            ["a", "b c", r#"d"e\f"#, "g h"]
        );
        assert_eq!(
            words(r#"x='a\b' $'t\t\x41\101\u00e9\cA\z' $"q""#),
            [r"x=a\b", "t\tAA\u{e9}\u{1}\\z", "q"]
        );
        assert_eq!(words("a \\\nb ''"), ["a", "b", ""]);
        assert_eq!(split("'a"), Err(Unterminated::Quote));
        assert_eq!(split("a\\"), Err(Unterminated::Escape));
    }

    #[test]
    fn ansi_c_and_double_quotes_decode() {
        assert_eq!(
            split(r#"$'a\'b\n\x41\101\u00e9\ud83d\ude00' "q\"\\\n" $"c" '\n'"#).unwrap(),
            ["a'b\nAA\u{e9}\u{1f600}", "q\"\\\\n", "c", "\\n"]
        );
    }
}
