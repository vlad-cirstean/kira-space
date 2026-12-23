//! Hosts that bind shared widgets to state: the dialog, confirm, menu, toast and palette layers,
//! the tab strip and workbench frame, and the boot, update and relative-time views. One entity
//! per concern; a host reads its model and draws the matching `kira_ui` widget.

pub mod confirm;
pub mod hue;
pub mod layers;
pub mod menu;
pub mod palette;
pub mod tabs;
pub mod toasts;
pub mod window_boot;
