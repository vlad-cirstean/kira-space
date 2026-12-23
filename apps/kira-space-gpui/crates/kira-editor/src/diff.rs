//! The side by side view of two versions of a document.

use gpui::{
    AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, SharedString, Styled as _, Window, div,
};
use gpui_component::diff::{Diff, DiffFile, DiffMode, DiffState};
use kira_ui::mark::mark;
use similar::TextDiff;

use crate::EditorLanguage;

/// Lines kept around each change; the rest folds.
const CONTEXT_LINES: usize = 3;
/// The patch holds every line, so a fold can open.
const WHOLE_FILE: usize = usize::MAX / 4;

/// The two texts as one unified patch, the only form the library reads. `None` when equal.
fn files(original: &str, modified: &str, language: EditorLanguage) -> Option<Vec<DiffFile>> {
    if original == modified {
        return None;
    }
    let patch = TextDiff::from_lines(original, modified)
        .unified_diff()
        .context_radius(WHOLE_FILE)
        .header("a/document", "b/document")
        .to_string();
    let files = DiffFile::parse(&patch).ok()?;
    let name = language.highlighter().name();
    Some(files.into_iter().map(|f| f.with_language(name)).collect())
}

pub struct DiffView {
    original: SharedString,
    modified: SharedString,
    /// `None` while both sides are equal.
    state: Option<Entity<DiffState>>,
}

impl DiffView {
    pub fn new(
        original: impl Into<SharedString>,
        modified: impl Into<SharedString>,
        language: EditorLanguage,
        cx: &mut Context<Self>,
    ) -> Self {
        let (original, modified) = (original.into(), modified.into());
        let state = files(&original, &modified, language).map(|files| {
            cx.new(|cx| {
                DiffState::new(files, cx)
                    .with_mode(DiffMode::Split)
                    .with_context_lines(Some(CONTEXT_LINES))
            })
        });
        Self {
            original,
            modified,
            state,
        }
    }
}

impl Render for DiffView {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let body = div().id("diff-editor").size_full();
        let body = match &self.state {
            Some(state) => body.child(Diff::new(state).size_full()),
            // Equal sides show the one text.
            None => body.child(div().child(self.modified.clone())),
        };
        mark("diff-editor", body)
            .data("kira-diff-original-text", self.original.clone())
            .data("kira-diff-modified-text", self.modified.clone())
    }
}
