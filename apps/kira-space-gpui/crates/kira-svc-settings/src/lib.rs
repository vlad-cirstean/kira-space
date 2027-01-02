//! Settings, layout and the capture chord.

#![forbid(unsafe_code)]

mod block;
mod chord;
mod chords_generated;
mod layout;
mod leaves;
mod numbers;
mod read;
mod service;
mod sql;
pub mod testkit;
mod validate;
mod write;

pub use block::Block;
pub use layout::WINDOW_MODES;
pub use service::{Effect, Loaded, SettingsService, load};
