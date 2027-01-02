//! Moves a provider's user-level agent config into the app's settings and context (import) and
//! back (export). The one place that opens such a file: on a click, decoding mapped keys only.

#![forbid(unsafe_code)]

pub mod classify;
pub mod claude_export;
pub mod claude_import;
pub mod error;
pub mod export;
pub mod files;
pub mod import;
pub mod item;
pub mod jsonc;
pub mod mask;
pub mod names;
pub mod opencode_export;
pub mod opencode_import;
mod port;
pub mod read;
pub mod servers;
pub mod settings_edit;
pub mod targets;

pub use port::{Options, Port, Preview};

#[cfg(test)]
mod tests;
