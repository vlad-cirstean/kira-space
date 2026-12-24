//! The side by side view of two versions of a document.

use std::ops::Range;

use gpui::{
    AnyElement, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, SharedString, Styled as _,
    Subscription, Window, actions, div, relative,
};
use gpui_component::ActiveTheme as _;
use gpui_component::diff::{
    Diff, DiffFile, DiffHunkSeparator, DiffLinePosition, DiffMode, DiffSide, DiffSpanHighlight,
    DiffState,
};
use kira_ui::mark::mark;
use kira_ui::search_match;
use kira_ui::tokens::colours;
use similar::{ChangeTag, TextDiff};

use crate::find::Walk;
use crate::find_panel::{FindPanel, find_host, open_panel};
use crate::{EditorLanguage, Find, FindQuery};

pub(crate) const CONTEXT: &str = "KiraDiff";

actions!(kira_editor, [CaretUp, CaretDown]);

/// The line the user last put the caret on, counted from 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiffCaret {
    Original(usize),
    Modified(usize),
}

impl DiffCaret {
    fn position(self) -> (DiffSide, usize) {
        match self {
            Self::Original(line) => (DiffSide::Original, line),
            Self::Modified(line) => (DiffSide::Modified, line),
        }
    }
}

/// Lines kept around each change; the rest folds.
const CONTEXT_LINES: usize = 3;
/// The patch holds every line, so a fold can open.
const WHOLE_FILE: usize = usize::MAX / 4;

/// A hunk of context lines alone, which `similar` does not write for equal texts.
fn context_patch(text: &str) -> String {
    let count = text.lines().count();
    let mut patch = format!("--- a/document\n+++ b/document\n@@ -1,{count} +1,{count} @@\n");
    for line in text.lines() {
        patch.push(' ');
        patch.push_str(line);
        patch.push('\n');
    }
    patch
}

/// The two texts as one unified patch, the only form the library reads. `None` when both are empty.
fn files(original: &str, modified: &str, language: EditorLanguage) -> Option<Vec<DiffFile>> {
    let patch = if original != modified {
        TextDiff::from_lines(original, modified)
            .unified_diff()
            .context_radius(WHOLE_FILE)
            .missing_newline_hint(false)
            .header("a/document", "b/document")
            .to_string()
    } else if !original.is_empty() {
        context_patch(original)
    } else {
        return None;
    };
    let files = DiffFile::parse(&patch).ok()?;
    let name = language.highlighter().name();
    Some(files.into_iter().map(|f| f.with_language(name)).collect())
}

fn drawn(original: &str, modified: &str) -> Vec<String> {
    let lines = original.lines().count().max(modified.lines().count());
    let numbers = (1..=lines).map(|n| n.to_string());
    let both = original.lines().chain(modified.lines()).map(str::to_owned);
    let signs = ["+", "−"].map(str::to_owned);
    let folds = (1..=lines).map(|n| match n {
        1 => "1 unchanged line".to_owned(),
        n => format!("{n} unchanged lines"),
    });
    signs
        .into_iter()
        .chain(numbers)
        .chain(both)
        .chain(folds)
        .collect()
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
    /// What the library draws as text no mark reads: signs, line numbers and lines.
    drawn: Vec<String>,
    /// `None` while both sides are equal.
    state: Option<Entity<DiffState>>,
    hits: Vec<Hit>,
    walk: Walk,
    focus: FocusHandle,
    caret: Option<DiffCaret>,
    /// Shown muted after the modified caret line, such as who last changed it.
    blame: Option<SharedString>,
    /// The find bar, while open.
    panel: Option<(Entity<FindPanel>, Subscription)>,
}

impl EventEmitter<DiffCaret> for DiffView {}

/// The library draws rows of two cells, so no element holds one side: a spec reads and clicks
/// these unseen boxes over each half, whose clicks fall through to the rows.
fn side_probe(testid: &'static str, left: f32, text: &str, row_height: gpui::Pixels) -> AnyElement {
    let lines = text.lines().map(|line| {
        let line = kira_ui::mark::text(line.to_owned());
        mark("editor-line", div().h(row_height).child(line))
    });
    let lines = mark(
        "editor-lines",
        div()
            .size_full()
            .overflow_hidden()
            .text_color(kira_ui::mark::unseen())
            .children(lines),
    );
    let side = div()
        .absolute()
        .top_0()
        .left(relative(left))
        .w(relative(0.5))
        .h(row_height * text.lines().count() as f32)
        .child(lines);
    mark(testid, side).into_any_element()
}

find_host!(
    DiffView,
    |view, query, cx| view.find(&query, cx),
    |view, window, cx| window.focus(&view.focus, cx)
);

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
                    // Equal sides have nothing to fold around.
                    .with_context_lines((original != modified).then_some(CONTEXT_LINES))
            })
        });
        let drawn = drawn(&original, &modified);
        Self {
            original,
            modified,
            drawn,
            state,
            hits: Vec::new(),
            walk: Walk::default(),
            focus: cx.focus_handle(),
            caret: None,
            blame: None,
            panel: None,
        }
    }

    pub fn set_blame(&mut self, blame: Option<SharedString>, cx: &mut Context<Self>) {
        self.blame = blame;
        cx.notify();
    }

    fn set_caret(&mut self, caret: DiffCaret, cx: &mut Context<Self>) {
        if self.caret != Some(caret) {
            self.caret = Some(caret);
            cx.emit(caret);
            cx.notify();
        }
    }

    fn move_caret(&mut self, down: bool, cx: &mut Context<Self>) {
        let Some(caret) = self.caret else { return };
        let (side, line) = caret.position();
        let text = match side {
            DiffSide::Original => &self.original,
            DiffSide::Modified => &self.modified,
        };
        let line = if down {
            (line + 1).min(text.lines().count().max(1))
        } else {
            line.saturating_sub(1).max(1)
        };
        self.set_caret(
            match side {
                DiffSide::Original => DiffCaret::Original(line),
                DiffSide::Modified => DiffCaret::Modified(line),
            },
            cx,
        );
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

    pub fn clear_find(&mut self, cx: &mut Context<Self>) {
        self.hits = Vec::new();
        self.walk = Walk::default();
        cx.notify();
    }

    /// Opens the find bar, or focuses it.
    fn open_find(&mut self, _: &Find, window: &mut Window, cx: &mut Context<Self>) {
        open_panel(self, "", window, cx);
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

    fn suffixed(&self, diff: Diff, cx: &Context<Self>) -> Diff {
        let (Some(DiffCaret::Modified(line)), Some(blame), Some(state)) =
            (self.caret, self.blame.clone(), &self.state)
        else {
            return diff;
        };
        let Some(file) = state.read(cx).files().first() else {
            return diff;
        };
        let at = DiffLinePosition::new(file.path().clone(), DiffSide::Modified, line);
        diff.line_suffix(at, move |_, _| {
            let text = div()
                .flex_shrink_0()
                .pl_8()
                .text_color(colours::FG_MUTED.hsla())
                .child(kira_ui::mark::text(blame.clone()));
            mark("editor-blame", text)
        })
    }

    fn highlights(&self, cx: &Context<Self>) -> Vec<DiffSpanHighlight> {
        self.hits
            .iter()
            .enumerate()
            .filter_map(|(at, hit)| {
                let fill = if at == self.walk.current {
                    colours::SEARCH_MATCH_CURRENT.hsla()
                } else {
                    search_match()
                };
                let position = self.position(hit, cx)?;
                Some(DiffSpanHighlight::new(position, hit.span.clone()).with_background(fill))
            })
            .collect()
    }
}

impl Render for DiffView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        for run in &self.drawn {
            kira_ui::mark::painted(run);
        }
        let body = div().id("diff-editor").size_full().relative();
        let probes = (kira_ui::mark::RECORDING && self.state.is_some()).then(|| {
            let row_height = cx.theme().mono_font_size * 1.6;
            [
                side_probe("diff-original", 0., &self.original, row_height),
                side_probe("diff-modified", 0.5, &self.modified, row_height),
            ]
        });
        let view = cx.entity();
        let body = match &self.state {
            Some(state) => body.child(
                self.suffixed(Diff::new(state), cx)
                    // As the web's editor, which has no file or hunk header.
                    .header_visible(false)
                    .hunk_separator(DiffHunkSeparator::Simple)
                    .span_highlights(self.highlights(cx))
                    .on_line_click(move |at, _, window, cx| {
                        view.update(cx, |this, cx| {
                            window.focus(&this.focus, cx);
                            let line = at.line();
                            let caret = match at.side() {
                                DiffSide::Original => DiffCaret::Original(line),
                                DiffSide::Modified => DiffCaret::Modified(line),
                            };
                            this.set_caret(caret, cx);
                        });
                    })
                    .size_full(),
            ),
            // Two empty sides.
            None => body.child(div().child(self.modified.clone())),
        };
        let body = body.children(probes.into_iter().flatten());
        let host = div()
            .size_full()
            .flex()
            .flex_col()
            .key_context(CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(Self::open_find))
            .on_action(cx.listener(|this, _: &CaretUp, _, cx| this.move_caret(false, cx)))
            .on_action(cx.listener(|this, _: &CaretDown, _, cx| this.move_caret(true, cx)))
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
