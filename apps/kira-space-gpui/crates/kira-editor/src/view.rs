//! The editor view.

use gpui::{
    App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, SharedString,
    Styled as _, Window, div,
};
use gpui_component::input::EditorState;

use crate::EditorLanguage;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EditorOptions {
    pub language: EditorLanguage,
    /// The accessible name.
    pub label: SharedString,
    pub readonly: bool,
    /// Blends into its surface: no border or background of its own.
    pub flush: bool,
    pub soft_wrap: bool,
}

/// One document in a code editor.
pub struct Editor {
    state: Entity<EditorState>,
    options: EditorOptions,
}

impl Editor {
    pub fn new(
        options: EditorOptions,
        text: impl Into<SharedString>,
        window: &mut Window,
        cx: &mut App,
    ) -> Entity<Self> {
        let (language, wrap, text) = (options.language, options.soft_wrap, text.into());
        let state = cx.new(|cx| {
            EditorState::new(window, cx)
                .language(language.highlighter().name())
                .soft_wrap(wrap)
                .default_value(text)
        });
        cx.new(|_| Self { state, options })
    }

    pub fn text(&self, cx: &App) -> SharedString {
        self.state.read(cx).value()
    }

    pub fn set_text(
        &mut self,
        text: impl Into<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let text = text.into();
        self.state
            .update(cx, |state, cx| state.set_value(text, window, cx));
    }
}

impl Render for Editor {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let input = gpui_component::input::Editor::new(&self.state)
            .readonly(self.options.readonly)
            .appearance(!self.options.flush)
            .bordered(!self.options.flush);
        div().size_full().child(input)
    }
}
