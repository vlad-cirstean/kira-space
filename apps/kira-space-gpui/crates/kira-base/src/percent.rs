//! Percent encoding, for the app and the services.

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

/// Go's `url.QueryEscape`: a space is `+`.
#[must_use]
pub fn query_escape(text: &str) -> String {
    encode(text, "-_.~ ").replace(' ', "+")
}
