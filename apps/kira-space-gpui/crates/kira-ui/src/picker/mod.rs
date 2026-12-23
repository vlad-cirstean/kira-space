//! Combobox and the project and branch pickers.
//!
//! gpui-component's `Select` owns its popup and draws plain options: no mark per option, no
//! ranking by detail, no cap. The capped list is the part it lacks, so `combobox` is written here;
//! `popover` wraps gpui-component's popover for the popup.

mod combobox;
mod popover;
mod presets;
mod rank;

pub use combobox::{Combobox, combobox};
pub use popover::{PickerPopover, picker_popover};
pub use presets::{BranchItem, ProjectItem, branch_picker, project_picker};
pub use rank::{
    Capped, PickerGroup, PickerOption, Ranked, RankedOptions, Section, rank_options, sectionize,
};
