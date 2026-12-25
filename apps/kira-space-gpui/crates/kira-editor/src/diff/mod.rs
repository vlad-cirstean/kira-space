//! The view of two versions of a document, side by side or inline.

mod marks;
mod probes;

use std::cell::Cell;
use std::collections::BTreeSet;
use std::ops::Range;
use std::rc::Rc;

use gpui::{
    AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent, ParentElement as _, Pixels,
    Point, Render, SharedString, Styled as _, Subscription, Window, actions, canvas, div, px,
};
use gpui_component::diff::{
    Diff, DiffFile, DiffHunkSeparator, DiffLinePosition, DiffMode, DiffSide, DiffSpanHighlight,
    DiffState,
};
use kira_ui::mark::mark;
use kira_ui::search_match;
use kira_ui::tokens::colours;
use similar::{ChangeTag, DiffTag, TextDiff};

pub use marks::{DiffLineAction, DiffMarkIds, DiffMarks, DiffNote, DiffRow};

use crate::find::Walk;
use crate::find_panel::{FindPanel, find_host, open_panel};
use crate::{EditorLanguage, Find, FindQuery};

pub(crate) const CONTEXT: &str = "KiraDiff";
const CARD_SHARE: f32 = 0.8;
/// Twelve lines of the diff's text.
const CARD_ROOM: Pixels = px(216.0);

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

/// Where the changes are, by their line in the modified text.
fn anchors(original: &str, modified: &str) -> Vec<usize> {
    TextDiff::from_lines(original, modified)
        .ops()
        .iter()
        .filter(|op| op.tag() != DiffTag::Equal)
        // A deletion at the top sits on the first line.
        .map(|op| op.new_range().start + 1)
        .map(|line| line.min(modified.lines().count().max(1)))
        .collect()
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
    inline: bool,
    anchors: Vec<usize>,
    /// The change stepped to last, or the one the user put the caret after.
    change: Option<usize>,
    boxes: probes::Boxes,
    /// Shown muted after the modified caret line, such as who last changed it.
    blame: Option<SharedString>,
    /// The find bar, while open.
    panel: Option<(Entity<FindPanel>, Subscription)>,
    marks: Rc<DiffMarks>,
    hovered: Option<(DiffSide, usize)>,
    /// The height last drawn, which caps a card.
    height: Rc<Cell<Pixels>>,
}

impl EventEmitter<DiffCaret> for DiffView {}
impl EventEmitter<DiffLineAction> for DiffView {}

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
        let anchors = anchors(&original, &modified);
        Self {
            original,
            modified,
            drawn,
            state,
            hits: Vec::new(),
            walk: Walk::default(),
            focus: cx.focus_handle(),
            caret: None,
            inline: false,
            anchors,
            change: None,
            boxes: probes::Boxes::default(),
            blame: None,
            panel: None,
            marks: Rc::default(),
            hovered: None,
            height: Rc::default(),
        }
    }

    /// How tall a card under a line may grow before it scrolls: most of the view, never less
    /// than a dozen lines.
    pub fn card_height(&self) -> Rc<dyn Fn() -> Pixels> {
        let height = self.height.clone();
        Rc::new(move || (height.get() * CARD_SHARE).max(CARD_ROOM))
    }

    /// Replaces what the host draws over the diff, and unfolds the lines newly marked.
    pub fn set_marks(&mut self, marks: DiffMarks, cx: &mut Context<Self>) {
        let marked = |marks: &DiffMarks| -> BTreeSet<usize> {
            let notes = marks.notes.iter().map(|note| note.line);
            notes.chain(marks.numbers.keys().copied()).collect()
        };
        let shown = marked(&self.marks);
        let fresh: Vec<usize> = marked(&marks).difference(&shown).copied().collect();
        self.marks = Rc::new(marks);
        if let (Some(state), Some(path)) = (self.state.clone(), self.path(cx)) {
            state.update(cx, |state, cx| {
                for line in fresh {
                    let at = DiffLinePosition::new(path.clone(), DiffSide::Modified, line);
                    state.unfold_line(&at, cx);
                }
            });
        }
        cx.notify();
    }

    fn path(&self, cx: &Context<Self>) -> Option<SharedString> {
        let file = self.state.as_ref()?.read(cx).files().first()?;
        Some(file.path().clone())
    }

    fn hover(&mut self, at: &DiffLinePosition, over: bool, cx: &mut Context<Self>) {
        let line = (at.side(), at.line());
        if over && self.hovered != Some(line) {
            self.hovered = Some(line);
            cx.notify();
        } else if !over && self.hovered == Some(line) {
            self.hovered = None;
            cx.notify();
        }
    }

    /// Asks the host for a menu over the selected lines, else the hovered or caret line.
    fn ask_menu(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        if !self.marks.menu {
            return;
        }
        let selected = self
            .state
            .as_ref()
            .and_then(|state| state.read(cx).selected_source_lines(cx))
            .filter(|(side, ..)| *side == DiffSide::Modified)
            .map(|(_, start, end)| (start, end));
        let single = match (self.hovered, self.caret) {
            (Some((DiffSide::Modified, line)), _) => Some(line),
            (_, Some(DiffCaret::Modified(line))) => Some(line),
            _ => None,
        };
        if let Some((start, end)) = selected.or(single.map(|line| (line, line))) {
            cx.emit(DiffLineAction::Menu { at, start, end });
        }
    }

    pub fn set_blame(&mut self, blame: Option<SharedString>, cx: &mut Context<Self>) {
        self.blame = blame;
        cx.notify();
    }

    pub fn set_inline(&mut self, inline: bool, cx: &mut Context<Self>) {
        if self.inline == inline {
            return;
        }
        self.inline = inline;
        if let Some(state) = &self.state {
            let mode = match inline {
                true => DiffMode::Unified,
                false => DiffMode::Split,
            };
            state.update(cx, |state, cx| state.set_mode(mode, cx));
        }
        cx.notify();
    }

    fn next_change(&self, forward: bool) -> Option<usize> {
        let next = match (self.change, forward) {
            (None, true) => 0,
            (None, false) => return None,
            (Some(at), true) => at + 1,
            (Some(at), false) => at.checked_sub(1)?,
        };
        (next < self.anchors.len()).then_some(next)
    }

    /// Whether a change lies beyond the current one.
    pub fn can_step_change(&self, forward: bool) -> bool {
        self.next_change(forward).is_some()
    }

    /// Moves the caret to the next or previous change; `false` when none is left that way.
    pub fn step_change(&mut self, forward: bool, cx: &mut Context<Self>) -> bool {
        let next = self.next_change(forward);
        if let Some(at) = next {
            self.show_change(at, cx);
        }
        next.is_some()
    }

    /// Goes to the first change, or the last.
    pub fn land(&mut self, last: bool, cx: &mut Context<Self>) {
        let at = if last {
            self.anchors.len().checked_sub(1)
        } else {
            (!self.anchors.is_empty()).then_some(0)
        };
        if let Some(at) = at {
            self.show_change(at, cx);
        }
    }

    fn show_change(&mut self, at: usize, cx: &mut Context<Self>) {
        self.change = Some(at);
        let line = self.anchors[at];
        self.set_caret(DiffCaret::Modified(line), cx);
        self.reveal_line(DiffSide::Modified, line, cx);
    }

    /// Scrolls to one line, opening the fold that holds it.
    pub fn reveal_line(&mut self, side: DiffSide, line: usize, cx: &mut Context<Self>) {
        let Some(state) = &self.state else { return };
        let Some(file) = state.read(cx).files().first() else {
            return;
        };
        let at = DiffLinePosition::new(file.path().clone(), side, line);
        state.update(cx, |state, cx| state.scroll_to_line(at, cx));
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
        let last = text.lines().count().max(1);
        let ahead: Box<dyn Iterator<Item = usize>> = if down {
            Box::new(line + 1..=last)
        } else {
            Box::new((1..line).rev())
        };
        let Some(state) = self.state.clone() else {
            return;
        };
        let Some(path) = state
            .read(cx)
            .files()
            .first()
            .map(|file| file.path().clone())
        else {
            return;
        };
        // Folded lines are passed over, and the view follows the caret.
        let next = state.update(cx, |state, cx| {
            ahead.into_iter().find(|line| {
                state.step_to_line(&DiffLinePosition::new(path.clone(), side, *line), cx)
            })
        });
        let Some(line) = next else { return };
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
        self.open_search(window, cx);
    }

    /// Opens the find bar, for a host that answers the app's Find.
    pub fn open_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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

    /// Has the diff report its boxes, in a build that records marks.
    fn reporting(&self, diff: Diff) -> Diff {
        if !kira_ui::mark::RECORDING {
            return diff;
        }
        let boxes = self.boxes.clone();
        diff.on_box_layout(move |at, _, _| boxes.borrow_mut().push(at.clone()))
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
            let sides = probes::Sides {
                original: self.original.clone(),
                modified: self.modified.clone(),
                inline: self.inline,
                active: match self.caret {
                    Some(DiffCaret::Modified(line)) => Some(line),
                    _ => None,
                },
                marks: self.marks.clone(),
                offered: marks::offered(&self.marks, self.hovered),
            };
            probes::overlay(self.boxes.clone(), sides)
        });
        let view = cx.entity();
        let hovering = view.clone();
        let diff = self.state.as_ref().map(|state| {
            let diff = self.reporting(self.suffixed(Diff::new(state), cx));
            match self.path(cx) {
                Some(path) => {
                    let held = &self.marks;
                    marks::apply(diff, held, self.hovered, &path, self.inline, &view)
                }
                None => diff,
            }
        });
        let body = match diff {
            Some(diff) => body.child(
                diff
                    // As the web's editor, which has no file or hunk header.
                    .header_visible(false)
                    // Monaco draws no box of its own.
                    .border_0()
                    .rounded_none()
                    .hunk_separator(DiffHunkSeparator::Simple)
                    .span_highlights(self.highlights(cx))
                    .on_line_hover_change(move |at, over, _, cx| {
                        hovering.update(cx, |this, cx| this.hover(at, over, cx));
                    })
                    .on_line_click(move |at, _, window, cx| {
                        view.update(cx, |this, cx| {
                            window.focus(&this.focus, cx);
                            let line = at.line();
                            let caret = match at.side() {
                                DiffSide::Original => DiffCaret::Original(line),
                                DiffSide::Modified => DiffCaret::Modified(line),
                            };
                            if let DiffCaret::Modified(line) = caret {
                                let passed = this.anchors.partition_point(|a| *a <= line);
                                this.change = passed.checked_sub(1);
                            }
                            this.set_caret(caret, cx);
                        });
                    })
                    .size_full(),
            ),
            // Two empty sides.
            None => body.child(div().child(self.modified.clone())),
        };
        let height = self.height.clone();
        let measure = canvas(
            move |bounds, _, _| height.set(bounds.size.height),
            |_, _, _, _| {},
        )
        .absolute()
        .size_full();
        let body = body.child(measure).children(probes).on_mouse_down(
            MouseButton::Right,
            cx.listener(|this, event: &MouseDownEvent, _, cx| this.ask_menu(event.position, cx)),
        );
        // The find bar sits inside the editor, as the web's widget does.
        let area = div()
            .size_full()
            .flex()
            .flex_col()
            .children(self.panel.as_ref().map(|(panel, _)| panel.clone()))
            .child(div().flex_1().min_h_0().child(body));
        let host = div()
            .size_full()
            .flex()
            .flex_col()
            .key_context(CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(Self::open_find))
            .on_action(cx.listener(|this, _: &CaretUp, _, cx| this.move_caret(false, cx)))
            .on_action(cx.listener(|this, _: &CaretDown, _, cx| this.move_caret(true, cx)))
            .child(mark("editor", area));
        mark("diff-editor", host)
            .data(
                "layout",
                if self.inline {
                    "inline"
                } else {
                    "side-by-side"
                },
            )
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
