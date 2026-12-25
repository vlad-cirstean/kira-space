//! "+N more" under a card's rows. The shared `Disclosure` draws a chevron across the full width.

use gpui::{
    App, IntoElement, ParentElement as _, RenderOnce, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window,
};
use kira_ui::controls::{Press, focus_for, pressable};
use kira_ui::scale::Space;
use kira_ui::style::KiraStyle as _;
use kira_ui::tokens::colours;
use kira_ui::{mark, text};

#[derive(IntoElement)]
pub(crate) struct FoldToggle {
    task_id: String,
    open: bool,
    label: String,
    press: Press,
}

impl FoldToggle {
    pub(crate) fn new(
        task_id: String,
        open: bool,
        label: String,
        press: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            task_id,
            open,
            label,
            press: std::rc::Rc::new(press),
        }
    }
}

impl RenderOnce for FoldToggle {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let id = SharedString::from(format!("ade-branch-fold-{}", self.task_id));
        let focus = focus_for(&id, window, cx);
        let body = pressable(id, &focus, false, Some(self.press))
            .role(Role::Button)
            .aria_expanded(self.open)
            .pad_x(Space::S4)
            .pad_y(Space::S2)
            .cursor_pointer()
            .text_color(colours::ACCENT.hsla())
            .child(text(self.label));
        mark("ade-branch-fold", body).focus(&focus)
    }
}
