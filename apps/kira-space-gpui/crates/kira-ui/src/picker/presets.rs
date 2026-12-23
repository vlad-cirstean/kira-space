//! The project and branch pickers: option lists for the two data shapes, over `combobox`.

use gpui::SharedString;

use super::combobox::{Combobox, combobox};
use super::rank::{PickerGroup, PickerOption};

#[derive(Clone, Debug)]
pub struct ProjectItem {
    pub id: SharedString,
    pub name: SharedString,
    /// Shown dimmed after the name, and searched.
    pub path: SharedString,
    pub current: bool,
}

/// Projects, the current one leading; the path is the detail.
pub fn project_picker(testid: impl Into<SharedString>, projects: &[ProjectItem]) -> Combobox {
    let options = projects
        .iter()
        .map(|p| {
            PickerOption::new(p.id.clone(), p.name.clone())
                .detail(p.path.clone())
                .current(p.current)
        })
        .collect();
    combobox(testid, options)
}

#[derive(Clone, Debug)]
pub struct BranchItem {
    pub name: SharedString,
    pub current: bool,
    pub remote: bool,
}

/// Branches in a local and a remote group, the current one leading. The caller adds
/// `.custom(..)` to create a branch from typed text.
pub fn branch_picker(
    testid: impl Into<SharedString>,
    branches: &[BranchItem],
    local_label: impl Into<SharedString>,
    remote_label: impl Into<SharedString>,
) -> Combobox {
    let options = branches
        .iter()
        .map(|b| {
            PickerOption::new(b.name.clone(), b.name.clone())
                .group(if b.remote { "remote" } else { "local" })
                .current(b.current)
        })
        .collect();
    combobox(testid, options).groups(vec![
        PickerGroup {
            id: "local".into(),
            label: local_label.into(),
        },
        PickerGroup {
            id: "remote".into(),
            label: remote_label.into(),
        },
    ])
}
