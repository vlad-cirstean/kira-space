//! The terminal widget: `alacritty_terminal` for the model, one canvas for the drawing, the
//! app's terminal store for the process.

mod input;
mod keys;
mod links;
mod palette;
mod paths;
mod screen;
mod serialize;
mod view;

pub use screen::{tail_text, watch_sessions};
pub use view::TerminalView;
