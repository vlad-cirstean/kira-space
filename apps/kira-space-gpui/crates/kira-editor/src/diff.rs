//! The side by side view of two versions of a document.

use gpui::{Context, IntoElement, Render, SharedString, Window, div};

use crate::EditorLanguage;

pub struct DiffView {
    pub original: SharedString,
    pub modified: SharedString,
    pub language: EditorLanguage,
}

impl DiffView {
    pub fn new(
        original: impl Into<SharedString>,
        modified: impl Into<SharedString>,
        language: EditorLanguage,
    ) -> Self {
        Self {
            original: original.into(),
            modified: modified.into(),
            language,
        }
    }
}

impl Render for DiffView {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}
