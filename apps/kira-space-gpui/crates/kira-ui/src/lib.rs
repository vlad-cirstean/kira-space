//! Shared GPUI views: element marks and the widgets that carry them.

pub mod fonts;
pub mod mark;
mod widgets;

pub use mark::{Mark, Text, mark, text};
pub use widgets::{Button, TextInput, button, text_input};
