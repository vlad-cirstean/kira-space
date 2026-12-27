//! Hosts that bind shared widgets to state: the dialog, confirm, menu, toast and palette layers,
//! the tab strip and workbench frame, and the boot, update and relative-time views. One entity
//! per concern; a host reads its model and draws the matching `kira_ui` widget.

/// The name the shell shows for the product.
pub const PRODUCT: &str = "Kira Space";

pub mod agent_start;
pub mod approval;
pub mod blame_status;
pub mod boot_failure;
pub mod choice;
pub mod chord;
pub mod collection_menu;
pub mod config_secrets;
pub mod confirm;
pub mod copy;
pub mod corner;
pub mod dialog_host;
pub mod frame;
pub mod hue;
pub mod inline_edit;
pub mod layers;
pub mod menu;
pub mod method;
mod new_tab;
pub mod overlays;
pub mod palette;
pub mod panel_search;
pub mod query_state;
pub mod refresh;
pub mod relative;
pub mod reveal;
pub mod run_state;
pub mod save_failure;
pub mod swatch;
pub mod tab_views;
pub mod tabs;
pub mod task_bar;
pub mod toasts;
pub mod tree_panel;
pub mod update;
pub mod waiting;
pub mod window_boot;
pub mod window_drag;
