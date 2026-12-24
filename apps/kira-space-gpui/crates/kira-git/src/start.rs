//! Git's "no repository open" view.

use gpui::prelude::*;
use gpui::{Context, Entity, Window, div};
use kira_core::mode::ModeStore;
use kira_core::slices::SliceWindow;
use kira_core::text::t;
use kira_i18n::messages::catalog::space;
use kira_ui::controls::{ButtonSize, ButtonVariant, action_button, empty_state};
use kira_ui::mark::mark;

pub(crate) struct GitStart {
    mode: Entity<ModeStore>,
}

impl GitStart {
    pub(crate) fn new(win: &SliceWindow) -> Self {
        Self {
            mode: win.stores.mode.clone(),
        }
    }
}

impl Render for GitStart {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mode = self.mode.clone();
        // Repositories are imported in ADE.
        let import = action_button("git-start-import")
            .variant(ButtonVariant::DialogPrimary)
            .size(ButtonSize::KiraLg)
            .icon("repo")
            .label(t(cx, space::REPO_MANAGE_LABEL, &[]))
            .on_press(move |_, cx| mode.update(cx, |mode, cx| mode.set_mode("ade", cx)));
        let state = empty_state(t(cx, space::REPO_NO_REPO_OPEN_EMPTY, &[]))
            .icon("source-control")
            .fill(true)
            .child(import);
        mark("git-start", div().size_full().child(state)).data("slot", "module-start")
    }
}
