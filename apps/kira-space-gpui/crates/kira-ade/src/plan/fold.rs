//! "+N more" under a card's rows. The shared `Disclosure` draws a chevron across the full width.

use gpui::{
    App, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce, SharedString, Window,
};
use kira_ui::controls::{ButtonSize, ButtonVariant, Press, action_button};
use kira_ui::row;
use kira_ui::scale::Space;
use kira_ui::style::KiraStyle as _;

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
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let id = SharedString::from(format!("ade-branch-fold-{}", self.task_id));
        let press = self.press;
        let button = action_button("ade-branch-fold")
            .focus_key(id.clone())
            .label(self.label)
            .variant(ButtonVariant::Link)
            .size(ButtonSize::Inline)
            .expanded(self.open)
            .on_press(move |window, cx| press(window, cx));
        row(Space::S0)
            .id(id)
            .pad_x(Space::S4)
            .pad_y(Space::S2)
            .child(button)
    }
}
