//! The terminal view over `alacritty_terminal`.

use gpui::{App, AppContext as _, Context, Entity, IntoElement, Render, SharedString, Window, div};

/// The screen of one terminal tab. The process and its output belong to the terminals store.
pub struct TerminalView {
    tab_id: SharedString,
}

impl TerminalView {
    pub fn new(tab_id: impl Into<SharedString>, cx: &mut App) -> Entity<Self> {
        let tab_id = tab_id.into();
        cx.new(|_| Self { tab_id })
    }

    pub fn tab_id(&self) -> &SharedString {
        &self.tab_id
    }
}

impl Render for TerminalView {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}
