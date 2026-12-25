//! Dragging a connection row onto another to reorder them. The list's own reorder also binds
//! Alt+arrows, which the tree does not have.

use gpui::{
    Context, IntoElement, ParentElement as _, Render, SharedString, Styled as _, Window, div, px,
};
use kira_ui::KiraStyle as _;
use kira_ui::Space;
use kira_ui::mark::text;
use kira_ui::scale::HAIRLINE;
use kira_ui::tokens::colours;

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
        div()
            .pad_x(Space::S2)
            .bg(colours::BG_ELEVATED.hsla())
            .border(px(HAIRLINE))
            .border_color(colours::BORDER.hsla())
            .child(text(self.name.clone()))
    }
}
