//! Shared GPUI views: element marks and the widgets that carry them.

#[macro_use]
mod builder;
pub mod ansi;
pub mod controls;
pub mod fonts;
pub mod forms;
#[cfg(feature = "gallery")]
pub mod gallery;
pub mod icon;
pub mod layout;
pub mod list;
pub mod log;
pub mod mark;
pub mod overlay;
pub mod panel;
pub mod picker;
pub mod roots;
pub mod scale;
pub mod scroll;
mod setters;
pub mod style;
pub mod table;
pub mod theme;
pub mod timer;
pub mod tokens;
pub mod tree;
mod wrap;

pub use icon::{KiraIcon, icon};
pub use layout::{
    Separator, Side, column, data_line, elbow, grow, hatch, row, ruled, separator, spacer,
    title_band,
};
pub use mark::{Mark, Pending, Text, mark, text};
pub use scale::{Height, IconSize, Radius, Space, Width};
pub use scroll::{ScrollThumbs, ThumbsOf};
pub use style::{Density, FocusRing, KiraStyle, TextSize, Truncate, faded, search_match};
pub use style::{one_line, sr_only};
