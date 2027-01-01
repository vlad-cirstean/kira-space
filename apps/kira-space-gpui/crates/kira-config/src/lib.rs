//! Config as files: YAML, schema checks, references and config folders.

#![forbid(unsafe_code)]

mod problem;
mod schema;

pub use problem::{ConfigError, Problem};
pub use schema::Decode;

/// Identifies a file's text for conflict checks; empty for no file.
pub fn text_hash(text: &[u8]) -> String {
    use sha2::{Digest as _, Sha256};

    if text.is_empty() {
        return String::new();
    }
    format!("{:x}", Sha256::digest(text))
}
