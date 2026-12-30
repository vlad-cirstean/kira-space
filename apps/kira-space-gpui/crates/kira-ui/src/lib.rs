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
#[cfg(all(test, feature = "record"))]
mod testing;
pub mod theme;
pub mod timer;
pub mod tokens;
pub mod tree;
mod wrap;

pub use icon::{KiraIcon, app_icon, icon};
pub use layout::{
    Ground, Separator, Side, column, data_line, dialog_row, drop_slot, elbow, grow, hatch,
    pane_root, rail_bar, ring_over, row, rule_line, ruled, ruled_row, separator, spacer,
    title_band,
};
pub use mark::{Mark, Pending, Text, mark, selectable, text};
pub use scale::{Height, IconSize, Radius, Space, Width};
pub use scroll::{ScrollThumbs, ThumbsOf};
pub use setters::Fit;
pub use style::{Density, FocusRing, KiraStyle, TextSize, Truncate, faded, search_match};
pub use style::{one_line, sr_only};
