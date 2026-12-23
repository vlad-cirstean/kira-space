//! Shared GPUI views: element marks and the widgets that carry them.

#[macro_use]
mod builder;
pub mod controls;
pub mod fonts;
pub mod forms;
#[cfg(feature = "gallery")]
pub mod gallery;
pub mod icon;
pub mod list;
pub mod log;
pub mod mark;
pub mod overlay;
pub mod panel;
pub mod picker;
mod setters;
pub mod style;
pub mod theme;
pub mod timer;
pub mod tokens;
pub mod tree;
mod widgets;

pub use icon::{KiraIcon, icon};
pub use mark::{Mark, Pending, Text, mark, text};
pub use style::{Density, FocusRing, KiraStyle, TextSize, Truncate, faded};
pub use widgets::{Button, TextInput, button, text_input};
