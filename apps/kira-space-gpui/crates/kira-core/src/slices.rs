//! What one area of the app adds to the shell. The app lists its slices: this crate knows none.

use std::rc::Rc;

use gpui::{AnyView, App, Window};
use kira_wire::model::TabRecord;

use crate::boot::BootStep;
use crate::commands::Registration;
use crate::tabs::TabKind;

pub trait Slice {
    fn name(&self) -> &'static str;

    fn tab_kinds(&self) -> Vec<Rc<dyn TabKind>> {
        Vec::new()
    }

    fn boot_steps(&self) -> Vec<BootStep> {
        Vec::new()
    }

    /// Its command handlers for one window, which holds them as long as it lives.
    fn register_commands(&self, _window: &mut Window, _cx: &mut App) -> Vec<Registration> {
        Vec::new()
    }

    /// The view of one of its tabs; `None` for a tab of another slice.
    fn tab_view(&self, _tab: &TabRecord, _window: &mut Window, _cx: &mut App) -> Option<AnyView> {
        None
    }
}

/// The slices the app lists, in the order it lists them.
pub struct Slices(Vec<Rc<dyn Slice>>);

impl Slices {
    pub fn new(slices: Vec<Rc<dyn Slice>>) -> Self {
        Self(slices)
    }

    pub fn tab_kinds(&self) -> Vec<Rc<dyn TabKind>> {
        self.0.iter().flat_map(|slice| slice.tab_kinds()).collect()
    }

    pub fn boot_steps(&self) -> Vec<BootStep> {
        self.0.iter().flat_map(|slice| slice.boot_steps()).collect()
    }

    pub fn register_commands(&self, window: &mut Window, cx: &mut App) -> Vec<Registration> {
        self.0
            .iter()
            .flat_map(|slice| slice.register_commands(window, cx))
            .collect()
    }

    /// The first slice that knows the tab gives its view.
    pub fn tab_view(&self, tab: &TabRecord, window: &mut Window, cx: &mut App) -> Option<AnyView> {
        self.0
            .iter()
            .find_map(|slice| slice.tab_view(tab, window, cx))
    }
}
