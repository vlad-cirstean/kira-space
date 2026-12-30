//! Tabs, split panes, panels, bars and frames.
//!
//! Native: `split` wraps gpui-component's resizable group (clamping and container resize are its
//! own) and `StatusBar` its status bar regions. Lacking there, written here: the tab strip
//! (preview, dirty, rail, badge, pinned slot, sideways wheel) and marked tabs, plus the frames,
//! which only lay out slots.

mod detail_header;
mod frames;
mod grip;
mod split;
mod tab_strip;
mod tabs;
mod toolbar;

pub use detail_header::{DetailHeader, detail_header};
pub use frames::{
    FindBar, FindLabels, FindOption, FindOptions, PANE_GAP, Panel, SettingsEntry, SettingsFrame,
    StatusBar, WorkbenchFrame, find_bar, find_row, pane_frame, pane_well, panel, settings_frame,
    status_bar, workbench_frame,
};
pub use grip::{GripKey, GripPaint, drag_fill, on_reset, resize_grip};
pub use split::{SplitPane, SplitPanes, split_panes};
pub use tab_strip::{StripSize, TabItem, TabStrip, TabTint, TornOff, step_tab, tab_strip};
pub use tabs::{TabSpec, Tabs, tab_chip, tabs};
pub use toolbar::{Toolbar, ToolbarKind, status_line, toolbar};
