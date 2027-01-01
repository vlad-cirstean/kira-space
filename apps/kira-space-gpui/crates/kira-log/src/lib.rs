//! The log of the backend and the runner: `tracing` records as `slog` text lines, as the Go
//! processes write them. Records hold no arguments, results or error details.
//!
//! Only targets of crates named `kira*` are heard below `warn`.

#![forbid(unsafe_code)]

mod sink;
mod sweep;

pub use sink::{ROTATE_AT, Target, hook_panics, init, layer, set_level};
pub use sweep::sweep;
