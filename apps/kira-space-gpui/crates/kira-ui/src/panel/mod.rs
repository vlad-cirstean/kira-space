//! Tabs, split panes, panels, bars and frames.
//!
//! Native: `split` wraps gpui-component's resizable group (clamping and container resize are its
//! own) and `StatusBar` its status bar regions. Lacking there, written here: the tab strip
//! (preview, dirty, rail, badge, pinned slot, sideways wheel) and marked tabs, plus the frames,
//! which only lay out slots.

mod frames;
mod split;
mod tab_strip;
mod tabs;

pub use frames::{
    FindBar, FindLabels, FindOption, FindOptions, Panel, SettingsEntry, SettingsFrame, StatusBar,
    ViewBar, WorkbenchFrame, find_bar, panel, settings_frame, status_bar, view_bar,
    workbench_frame,
};
pub use split::{SplitPane, SplitPanes, split_panes};
pub use tab_strip::{TabItem, TabStrip, TabTint, TornOff, step_tab, tab_strip};
pub use tabs::{TabSpec, Tabs, tabs};
