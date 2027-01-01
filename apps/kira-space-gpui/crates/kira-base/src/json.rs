//! JSON as the Go app's decoder takes it.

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

#[cfg(test)]
mod tests {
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
}
