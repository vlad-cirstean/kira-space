//! Percent coding.

pub use kira_base::percent::{encode, query_escape};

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
