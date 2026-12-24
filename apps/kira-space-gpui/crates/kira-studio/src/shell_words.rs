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
    let ansi = open.dollar && open.quote == '\'';
    if !ansi && open.quote != '"' {
        return body.to_owned();
    }
    let mut out = String::with_capacity(body.len());
    let mut rest = body;
    while let Some(at) = rest.find('\\') {
        out.push_str(&rest[..at]);
        rest = &rest[at + 1..];
        let read = if ansi {
            ansi_escape(rest)
        } else {
            rest.chars()
                .next()
                .filter(|&c| c == '\\' || c == '"')
                .map(|c| (c, 1))
        };
        match read {
            Some((c, used)) => {
                out.push(c);
                rest = &rest[used..];
            }
            None => out.push('\\'),
        }
    }
    out.push_str(rest);
    out
}

/// The character and the bytes of `text` it took; `None` leaves the backslash as written.
fn ansi_escape(text: &str) -> Option<(char, usize)> {
    let first = text.chars().next()?;
    let simple = match first {
        '\\' | '\'' | '"' | '?' => Some(first),
        'a' => Some('\x07'),
        'b' => Some('\x08'),
        'e' | 'E' => Some('\x1b'),
        'f' => Some('\x0c'),
        'n' => Some('\n'),
        'r' => Some('\r'),
        't' => Some('\t'),
        'v' => Some('\x0b'),
        _ => None,
    };
    if let Some(c) = simple {
        return Some((c, 1));
    }
    let digits = |from: usize, max: usize, radix: u32| {
        let run = &text[from..];
        let len = run
            .bytes()
            .take(max)
            .take_while(|b| char::from(*b).is_digit(radix))
            .count();
        u32::from_str_radix(&run[..len], radix)
            .ok()
            .map(|value| (value, from + len))
    };
    let point = |value: u32| char::from_u32(value).unwrap_or(char::REPLACEMENT_CHARACTER);
    match first {
        '0'..='7' => digits(0, 3, 8).map(|(value, used)| (point(value & 0xff), used)),
        'x' => digits(1, 2, 16).map(|(value, used)| (point(value), used)),
        'u' => digits(1, 4, 16).map(|(value, used)| (point(value), used)),
        'U' => digits(1, 8, 16).map(|(value, used)| {
            let value = if value > 0x10_ffff {
                value & 0xffff
            } else {
                value
            };
            (point(value), used)
        }),
        'c' => {
            let next = text[1..]
                .chars()
                .next()
                .filter(|c| !matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}'))?;
            let control = match next {
                '?' => '\x7f',
                '@' => '\0',
                _ => point(u32::from(next) & 31),
            };
            Some((control, 1 + next.len_utf8()))
        }
        _ => None,
    }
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
}
