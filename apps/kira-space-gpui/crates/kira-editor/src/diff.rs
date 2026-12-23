//! The side by side view of two versions of a document.

use std::ops::Range;

use gpui::{
    AppContext as _, Context, Entity, FocusHandle, Focusable, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, Styled as _, Subscription, Window, div,
};
use gpui_component::diff::{
    Diff, DiffFile, DiffLinePosition, DiffMode, DiffSide, DiffSpanHighlight, DiffState,
};
use kira_ui::mark::mark;
use kira_ui::tokens::colours;
use similar::{ChangeTag, TextDiff};

use crate::find::Walk;
use crate::find_panel::{FindPanel, PanelEvent};
use crate::{EditorLanguage, Find, FindQuery};

pub(crate) const CONTEXT: &str = "KiraDiff";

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

/// A match on one line of one side.
#[derive(Debug, PartialEq, Eq)]
struct Hit {
    side: DiffSide,
    /// From one.
    line: usize,
    span: Range<usize>,
}

/// The matches over the lines the view shows, in its order: a removed line in the original, every
/// other line once in the modified text.
fn hits(original: &str, modified: &str, query: &FindQuery) -> Vec<Hit> {
    let mut out = Vec::new();
    for change in TextDiff::from_lines(original, modified).iter_all_changes() {
        let (side, index) = match change.tag() {
            ChangeTag::Delete => (DiffSide::Original, change.old_index()),
            ChangeTag::Insert | ChangeTag::Equal => (DiffSide::Modified, change.new_index()),
        };
        let Some(index) = index else { continue };
        let line = change.value().trim_end_matches(['\n', '\r']);
        for span in query.matches(line).unwrap_or_default() {
            out.push(Hit {
                side,
                line: index + 1,
                span,
            });
        }
    }
    out
}

pub struct DiffView {
    original: SharedString,
    modified: SharedString,
    /// `None` while both sides are equal.
    state: Option<Entity<DiffState>>,
    hits: Vec<Hit>,
    walk: Walk,
    focus: FocusHandle,
    /// The find bar, while open.
    panel: Option<(Entity<FindPanel>, Subscription)>,
}

impl Focusable for DiffView {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl DiffView {
    pub fn new(
        original: impl Into<SharedString>,
        modified: impl Into<SharedString>,
        language: EditorLanguage,
        cx: &mut Context<Self>,
    ) -> Self {
        crate::view::init(cx);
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
            hits: Vec::new(),
            walk: Walk::default(),
            focus: cx.focus_handle(),
            panel: None,
        }
    }

    /// Marks every match of `query` on the shown lines and scrolls to the first.
    pub fn find(&mut self, query: &FindQuery, cx: &mut Context<Self>) {
        self.hits = hits(&self.original, &self.modified, query);
        let spans = self.hits.iter().map(|hit| hit.span.clone()).collect();
        self.walk = Walk::new(spans, 0);
        self.walk.current = 0;
        // A match inside folded lines has to show.
        if let Some(state) = self.state.as_ref().filter(|_| !self.hits.is_empty()) {
            state.update(cx, DiffState::expand_unchanged);
        }
        self.reveal(cx);
    }

    pub fn find_step(&mut self, forward: bool, cx: &mut Context<Self>) {
        self.walk.step(forward);
        self.reveal(cx);
    }

    /// The current match and the count, as "3/7".
    pub fn find_counter(&self) -> String {
        self.walk.counter()
    }

    pub fn clear_find(&mut self, cx: &mut Context<Self>) {
        self.hits = Vec::new();
        self.walk = Walk::default();
        cx.notify();
    }

    /// Opens the find bar, or focuses it.
    fn open_find(&mut self, _: &Find, window: &mut Window, cx: &mut Context<Self>) {
        let panel = match &self.panel {
            Some((panel, _)) => panel.clone(),
            None => {
                let panel = cx.new(|cx| FindPanel::new(window, cx));
                let events = cx.subscribe_in(&panel, window, Self::on_panel);
                self.panel = Some((panel.clone(), events));
                panel
            }
        };
        panel.update(cx, |panel, cx| panel.open("", window, cx));
        cx.notify();
    }

    fn on_panel(
        &mut self,
        panel: &Entity<FindPanel>,
        event: &PanelEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            PanelEvent::Query => {
                let query = panel.read(cx).query();
                self.find(&query, cx);
            }
            PanelEvent::Next => self.find_step(true, cx),
            PanelEvent::Previous => self.find_step(false, cx),
            PanelEvent::Close => {
                self.panel = None;
                self.clear_find(cx);
                return window.focus(&self.focus, cx);
            }
        }
        let counter = self.find_counter();
        panel.update(cx, |panel, cx| panel.set_counter(counter, cx));
    }

    fn position(&self, hit: &Hit, cx: &Context<Self>) -> Option<DiffLinePosition> {
        let file = self.state.as_ref()?.read(cx).files().first()?;
        Some(DiffLinePosition::new(
            file.path().clone(),
            hit.side,
            hit.line,
        ))
    }

    fn reveal(&mut self, cx: &mut Context<Self>) {
        let target = self
            .hits
            .get(self.walk.current)
            .and_then(|hit| self.position(hit, cx));
        if let (Some(state), Some(target)) = (&self.state, target) {
            state.update(cx, |state, cx| state.scroll_to_line(target, cx));
        }
        cx.notify();
    }

    fn highlights(&self, cx: &Context<Self>) -> Vec<DiffSpanHighlight> {
        self.hits
            .iter()
            .enumerate()
            .filter_map(|(at, hit)| {
                // No token carries the web's 25% match mix: the selection fill stands in.
                let fill = if at == self.walk.current {
                    colours::SEARCH_MATCH_CURRENT
                } else {
                    colours::SELECT_TEXT
                };
                let position = self.position(hit, cx)?;
                Some(
                    DiffSpanHighlight::new(position, hit.span.clone()).with_background(fill.hsla()),
                )
            })
            .collect()
    }
}

impl Render for DiffView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = div().id("diff-editor").size_full();
        let body = match &self.state {
            Some(state) => body.child(
                Diff::new(state)
                    .span_highlights(self.highlights(cx))
                    .size_full(),
            ),
            // Equal sides show the one text.
            None => body.child(div().child(self.modified.clone())),
        };
        let host = div()
            .size_full()
            .flex()
            .flex_col()
            .key_context(CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(Self::open_find))
            .children(self.panel.as_ref().map(|(panel, _)| panel.clone()))
            .child(div().flex_1().min_h_0().child(body));
        mark("diff-editor", host)
            .data("kira-diff-original-text", self.original.clone())
            .data("kira-diff-modified-text", self.modified.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_follow_the_lines_shown() {
        let query = FindQuery {
            text: "a".to_owned(),
            ..FindQuery::default()
        };
        let found: Vec<_> = hits("a\nb a\nc\n", "a\nxx\nc a\n", &query)
            .into_iter()
            .map(|hit| (hit.side, hit.line, hit.span))
            .collect();
        assert_eq!(
            found,
            [
                (DiffSide::Modified, 1, 0..1),
                (DiffSide::Original, 2, 2..3),
                (DiffSide::Modified, 3, 2..3),
            ]
        );
    }
}
