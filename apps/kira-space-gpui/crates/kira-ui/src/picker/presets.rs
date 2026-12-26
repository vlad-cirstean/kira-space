//! The project and branch pickers: option lists for the two data shapes, over `combobox`.

use std::rc::Rc;

use gpui::{AnyElement, App, Div, ParentElement as _, SharedString, Styled as _, Window, div, px};

use super::combobox::{Combobox, ComboboxLabels, combobox};
use super::popover::{PickerClose, PickerPopover, picker_popover};
use super::rank::{PickerGroup, PickerOption};
use crate::forms::InputSize;
use crate::scale::{INLINE_PICKER_H, INLINE_PICKER_MAX_W};

#[derive(Clone, Debug)]
pub struct ProjectItem {
    pub id: SharedString,
    pub name: SharedString,
    /// Shown dimmed after the name, and searched.
    pub path: SharedString,
    pub current: bool,
}

/// The options of [`project_picker`]; build them when the projects change, not per frame.
pub fn project_options(projects: &[ProjectItem]) -> Rc<Vec<PickerOption>> {
    let options = projects
        .iter()
        .map(|p| {
            PickerOption::new(p.id.clone(), p.name.clone())
                .detail(p.path.clone())
                .current(p.current)
        })
        .collect();
    Rc::new(options)
}

/// Projects, the current one leading; the path is the detail.
pub fn project_picker(
    testid: impl Into<SharedString>,
    options: Rc<Vec<PickerOption>>,
    labels: ComboboxLabels,
) -> Combobox {
    combobox(testid, options, labels)
}

/// A picker drawn open in a page rather than from a trigger, as the web's `inline` one.
pub fn inline_picker(picker: Combobox) -> Div {
    div()
        .w_full()
        .max_w(px(INLINE_PICKER_MAX_W))
        .h(px(INLINE_PICKER_H))
        .child(picker)
}

#[derive(Clone, Debug)]
pub struct BranchItem {
    pub name: SharedString,
    pub current: bool,
    pub remote: bool,
}

/// The options of [`branch_picker`]; build them when the branches change, not per frame.
pub fn branch_options(branches: &[BranchItem]) -> Rc<Vec<PickerOption>> {
    let options = branches
        .iter()
        .map(|b| {
            PickerOption::new(b.name.clone(), b.name.clone())
                .group(if b.remote { "remote" } else { "local" })
                .current(b.current)
        })
        .collect();
    Rc::new(options)
}

/// The trigger of every branch picker: the branch icon, at a form control's height. A toolbar
/// sets `.size(InputSize::Kira)`.
pub fn branch_popover(
    testid: impl Into<SharedString>,
    label: impl Into<SharedString>,
    body: impl Fn(&PickerClose, &mut Window, &mut App) -> AnyElement + 'static,
) -> PickerPopover {
    picker_popover(testid, label, body)
        .icon("git-branch")
        .size(InputSize::KiraLg)
}

/// Branches in a local and a remote group, the current one leading. The caller adds
/// `.custom(..)` to create a branch from typed text.
pub fn branch_picker(
    testid: impl Into<SharedString>,
    options: Rc<Vec<PickerOption>>,
    local_label: impl Into<SharedString>,
    remote_label: impl Into<SharedString>,
    labels: ComboboxLabels,
) -> Combobox {
    combobox(testid, options, labels).groups(vec![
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
