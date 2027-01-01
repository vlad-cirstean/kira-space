//! The Docker service's engine side: endpoint and client, reads over raw engine JSON, and the
//! decisions behind events, logs, stats, editing and restore.

#![forbid(unsafe_code)]

pub mod actions;
pub mod disk;
pub mod edit;
pub mod engine;
pub mod events;
pub mod frames;
pub mod origin;
pub mod raw;
pub mod resources;
pub mod restore;
pub mod stats;

fn hex_digest(bytes: &[u8]) -> String {
    use sha2::{Digest as _, Sha256};
    use std::fmt::Write as _;
    let mut hex = String::new();
    for byte in Sha256::digest(bytes) {
        // Writing to a `String` does not fail.
        write!(hex, "{byte:02x}").ok();
    }
    hex
}
