//! Every text an agent gets: the registry, how a text renders and is checked, and the user's
//! overrides of it.

#![forbid(unsafe_code)]

mod check;
mod parts;
mod prompt;
pub mod registry;
mod store;
mod sync;
mod template;
mod vars;

pub use check::{MAX_TEXT_BYTES, validate_changes, validate_text};
pub use parts::render_parts;
pub use prompt::{Defaults, Prompt, Resolved, Source, render, render_example};
pub use registry::{App, Entry, entries, entry};
pub use store::{FILE, FOLDER, SaveError, Snapshot, State, Store, hash};
pub use sync::{decode_overrides, encode_overrides, validate_overrides};
pub use vars::{FieldShape, Record, Shape, Shaped, Vars};

#[cfg(test)]
mod tests;
