//! Dragging a connection row onto another to reorder them. The list's own reorder also binds
//! Alt+arrows, which the tree does not have.

use gpui::{Context, IntoElement, Render, SharedString, Window};
use kira_ui::list::drag_ghost;

/// The row under the pointer's drop line, and the side of it.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct DropAt {
    pub(crate) connection_id: String,
    pub(crate) after: bool,
}

#[derive(Clone)]
pub(crate) struct DraggedConnection {
    pub(crate) id: String,
    pub(crate) name: SharedString,
}

impl Render for DraggedConnection {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        drag_ghost(self.name.clone())
    }
}
