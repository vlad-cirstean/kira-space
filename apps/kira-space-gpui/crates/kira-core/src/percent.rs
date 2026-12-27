//! Percent coding.

use std::fmt::Write as _;

/// Every byte but ASCII letters, digits and `safe` as `%XX`.
#[must_use]
pub fn encode(text: &str, safe: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || safe.as_bytes().contains(&byte) {
            out.push(char::from(byte));
        } else {
            // Writing to a `String` cannot fail.
            write!(out, "%{byte:02X}").ok();
        }
    }
    out
}

/// `encodeURIComponent`.
#[must_use]
pub fn encode_component(text: &str) -> String {
    encode(text, "-_.!~*'()")
}

/// `decodeURIComponent`; `None` on a malformed escape or invalid UTF-8.
#[must_use]
pub fn decode_strict(text: &str) -> Option<String> {
    let mut out = Vec::with_capacity(text.len());
    let mut bytes = text.bytes();
    while let Some(byte) = bytes.next() {
        if byte != b'%' {
            out.push(byte);
            continue;
        }
        let digit = |b: Option<u8>| b.and_then(|b| char::from(b).to_digit(16));
        let high = digit(bytes.next())?;
        let low = digit(bytes.next())?;
        out.push(u8::try_from(high * 16 + low).ok()?);
    }
    String::from_utf8(out).ok()
}
