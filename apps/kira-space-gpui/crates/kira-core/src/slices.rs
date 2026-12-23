//! What one area of the app adds to the shell. The app lists its slices: this crate knows none.

use std::rc::Rc;

use gpui::{AnyView, App, Window};
use kira_wire::model::TabRecord;

use crate::boot::BootStep;
use crate::tabs::TabKind;

pub trait Slice {
    fn name(&self) -> &'static str;

    fn tab_kinds(&self) -> Vec<Rc<dyn TabKind>> {
        Vec::new()
    }

    fn boot_steps(&self) -> Vec<BootStep> {
        Vec::new()
    }

    /// Adds its commands to the command registry.
    fn register_commands(&self, _cx: &mut App) {}

    /// The view of one of its tabs; `None` for a tab of another slice.
    fn tab_view(&self, _tab: &TabRecord, _window: &mut Window, _cx: &mut App) -> Option<AnyView> {
        None
    }
}
