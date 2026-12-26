//! The view of two versions of a document, side by side or inline.

mod marks;
mod probes;
mod split;

use kira_ui::scale::{DIFF_CARD_ROOM, DIFF_FOLD_INSET, DIFF_RULER_LANE_W, DIFF_SIGN_W};
use std::borrow::Cow;
use std::cell::Cell;
use std::collections::BTreeSet;
use std::ops::Range;
use std::rc::Rc;

use gpui::{
    AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent, ParentElement as _, Pixels,
    Point, Render, SharedString, Styled as _, Subscription, Task, Window, actions, canvas, div, px,
    transparent_black,
};
use gpui_component::ActiveTheme as _;
use gpui_component::diff::{
    Diff, DiffDecoration, DiffFile, DiffHunkSeparator, DiffInlineUnit, DiffLinePosition,
    DiffLineRange, DiffLook, DiffMode, DiffOverview, DiffSide, DiffSpanHighlight, DiffState,
};
use kira_ui::controls::{SpinnerIcon, delayed, spinner};
use kira_ui::mark::mark;
use kira_ui::search_match;
use kira_ui::tokens::{Colour, colours};
use similar::{ChangeTag, DiffTag, DiffableStr as _, TextDiff};

pub use marks::{DiffLineAction, DiffMarkIds, DiffMarks, DiffNote, DiffRow};

use crate::find::Walk;
use crate::find_panel::{FindPanel, find_host, open_panel};
use crate::monaco;
use crate::view::{FindNext, FindPrevious};
use crate::{EditorLanguage, Find, FindQuery};

pub(crate) const CONTEXT: &str = "KiraDiff";
const CARD_SHARE: f32 = 0.8;
/// Twelve lines of the diff's text.
const CARD_ROOM: Pixels = px(DIFF_CARD_ROOM);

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

/// Texts longer than this in both sides together are compared off the UI thread.
const INLINE_BYTES: usize = 256 * 1024;

/// What the view reads from one comparison of its two texts.
struct Prepared {
    /// `None` when both texts are empty.
    files: Option<Vec<DiffFile>>,
    /// Where the changes are, by their line in the modified text.
    anchors: Vec<usize>,
    /// The lines the view shows, in its order, from zero: a removed line in the original, every
    /// other line once in the modified text.
    shown: Vec<(DiffSide, usize)>,
    /// The runs of lines one side alone has, as side, first and last line from one.
    alone: Vec<(DiffSide, usize, usize)>,
    inked: [Vec<Inked>; 2],
}

/// Lines kept around each change; the rest folds.
const CONTEXT_LINES: usize = 3;
/// The shortest run that folds, as the web's editor.
const FOLDED_LINES: usize = 3;
/// Monaco draws its ruler in the changed-text colour, twice as strong.
const RULER_STRENGTH: f32 = 2.0;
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

/// Monaco's lines of `text`: one more, and empty, after a final line break.
fn monaco_lines(text: &str) -> Cow<'_, str> {
    match text.is_empty() {
        true => Cow::Borrowed(text),
        false => Cow::Owned(format!("{text}\n")),
    }
}

/// Compares the two texts once. The library reads one unified patch alone.
fn prepare(original: &str, modified: &str, language: EditorLanguage) -> Prepared {
    let (old, new) = (monaco_lines(original), monaco_lines(modified));
    let diff = TextDiff::from_lines(old.as_ref(), new.as_ref());
    let patch = if original != modified {
        let patch = diff
            .unified_diff()
            .context_radius(WHOLE_FILE)
            .missing_newline_hint(false)
            .header("a/document", "b/document")
            .to_string();
        Some(patch)
    } else {
        (!original.is_empty()).then(|| context_patch(&old))
    };
    let files = patch.and_then(|patch| DiffFile::parse(&patch).ok());
    let name = language.highlighter().name();
    let files = files.map(|files| files.into_iter().map(|f| f.with_language(name)).collect());
    let last = new.lines().count().max(1);
    let anchors = diff
        .ops()
        .iter()
        .filter(|op| op.tag() != DiffTag::Equal)
        // A deletion at the top sits on the first line.
        .map(|op| (op.new_range().start + 1).min(last))
        .collect();
    let shown = diff
        .iter_all_changes()
        .filter_map(|change| match change.tag() {
            ChangeTag::Delete => Some((DiffSide::Original, change.old_index()?)),
            ChangeTag::Insert | ChangeTag::Equal => Some((DiffSide::Modified, change.new_index()?)),
        })
        .collect();
    let alone = diff
        .ops()
        .iter()
        .filter_map(|op| {
            let (side, lines) = match op.tag() {
                DiffTag::Delete => (DiffSide::Original, op.old_range()),
                DiffTag::Insert => (DiffSide::Modified, op.new_range()),
                DiffTag::Equal | DiffTag::Replace => return None,
            };
            Some((side, lines.start + 1, lines.end))
        })
        .collect();
    Prepared {
        files,
        anchors,
        shown,
        alone,
        inked: inked(original, modified, language),
    }
}

/// One overlaid colour of a line, which the library's own highlighting does not give.
struct Inked {
    /// From one.
    line: usize,
    span: Range<usize>,
    colour: Colour,
}

/// Where a side's entry sits in a pair kept by side.
fn column(side: DiffSide) -> usize {
    usize::from(side == DiffSide::Modified)
}

/// The run of `items`, which are in line order, that is on `line`.
fn on_line<T>(items: &[T], line: usize, of: impl Fn(&T) -> usize) -> &[T] {
    let from = items.partition_point(|item| of(item) < line);
    let len = items[from..].partition_point(|item| of(item) == line);
    &items[from..from + len]
}

/// The overlay of both texts, cut into lines and kept by side, each in line order: each text is
/// scanned whole, as a bracket pairs across lines.
fn inked(original: &str, modified: &str, language: EditorLanguage) -> [Vec<Inked>; 2] {
    // In `column` order.
    [original, modified].map(|text| {
        let mut out = Vec::new();
        let marks = monaco::marks(language, text);
        let (mut next, mut from) = (0, 0);
        for (line, content) in text.tokenize_lines().into_iter().enumerate() {
            let end = from + content.len();
            while let Some((range, colour)) = marks.get(next).filter(|(r, _)| r.start < end) {
                out.push(Inked {
                    line: line + 1,
                    span: range.start - from..range.end - from,
                    colour: *colour,
                });
                next += 1;
            }
            from = end;
        }
        out
    })
}

fn drawn(original: &str, modified: &str) -> Vec<String> {
    let (original, modified) = (monaco_lines(original), monaco_lines(modified));
    let lines = original.lines().count().max(modified.lines().count());
    let numbers = (1..=lines).map(|n| n.to_string());
    let both = original.lines().chain(modified.lines()).map(str::to_owned);
    // The signs, and the digit the number columns are sized by.
    let signs = ["+", "−", "0"].map(str::to_owned);
    let folds = (1..=lines).map(|n| match n {
        1 => "1 hidden line".to_owned(),
        n => format!("{n} hidden lines"),
    });
    signs
        .into_iter()
        .chain(numbers)
        .chain(both)
        .chain(folds)
        .collect()
}

/// The modified lines a host marks, which must not stay folded.
fn marked(marks: &DiffMarks) -> BTreeSet<usize> {
    let notes = marks.notes.iter().map(|note| note.line);
    // Revealing a comment, Monaco also opens the fold over its caret's first line.
    let first = (!marks.numbers.is_empty()).then_some(1);
    notes
        .chain(marks.numbers.keys().copied())
        .chain(first)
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

/// The matches over the lines the view shows, in its order.
fn hits(
    original: &str,
    modified: &str,
    shown: &[(DiffSide, usize)],
    query: &FindQuery,
) -> Vec<Hit> {
    // Split as the comparison does, so an index names the same line.
    let original = original.tokenize_lines();
    let modified = modified.tokenize_lines();
    let mut out = Vec::new();
    for &(side, index) in shown {
        let lines = match side {
            DiffSide::Original => &original,
            DiffSide::Modified => &modified,
        };
        let Some(line) = lines.get(index) else {
            continue;
        };
        let line = line.trim_end_matches(['\n', '\r']);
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

/// The find's matches, in the order it walks them, and found again by line.
#[derive(Default)]
struct Hits {
    all: Vec<Hit>,
    /// Places in `all`, by side. The lines of one side ascend as shown.
    sides: [Vec<usize>; 2],
}

impl Hits {
    fn new(all: Vec<Hit>) -> Self {
        let mut sides = [Vec::new(), Vec::new()];
        for (at, hit) in all.iter().enumerate() {
            sides[column(hit.side)].push(at);
        }
        Self { all, sides }
    }
}

/// The overlay's colours of one line, then the find's fills over them.
fn highlights(
    inked: &[Vec<Inked>; 2],
    hits: &Hits,
    current: usize,
    at: &DiffLinePosition,
) -> Vec<DiffSpanHighlight> {
    let (side, line) = (column(at.side()), at.line());
    let inked = on_line(&inked[side], line, |ink| ink.line)
        .iter()
        .map(|ink| {
            DiffSpanHighlight::new(at.clone(), ink.span.clone())
                .with_background(transparent_black())
                .with_foreground(ink.colour.hsla())
        });
    let found = on_line(&hits.sides[side], line, |&n| hits.all[n].line)
        .iter()
        .map(|&n| {
            let fill = if n == current {
                colours::SEARCH_MATCH_CURRENT.hsla()
            } else {
                search_match()
            };
            DiffSpanHighlight::new(at.clone(), hits.all[n].span.clone()).with_background(fill)
        });
    inked.chain(found).collect()
}

pub struct DiffView {
    original: SharedString,
    modified: SharedString,
    language: EditorLanguage,
    /// Digits of the higher line number of the two texts.
    number_digits: u32,
    /// What the library draws as text no mark reads: signs, line numbers and lines.
    drawn: Vec<String>,
    /// `None` while both sides are empty, or are still being compared.
    state: Option<Entity<DiffState>>,
    /// The comparison of long texts; `None` once its result is in.
    preparing: Option<Task<()>>,
    /// Long texts were compared and the heap their work freed is not yet released.
    releasing: bool,
    highlighting: Option<Subscription>,
    shown: Vec<(DiffSide, usize)>,
    alone: Vec<(DiffSide, usize, usize)>,
    /// Shared with the drawn diff, which reads them line by line.
    inked: Rc<[Vec<Inked>; 2]>,
    /// Whether the original column of a split diff has the room of Monaco's glyph margin.
    glyph_margin: bool,
    /// Draws in Monaco's own face, whatever the data font.
    fixed_font: bool,
    /// Long lines break at the column, as the web's `wordWrap: 'on'`.
    wrap: bool,
    /// What was asked for while comparing.
    landing: Option<bool>,
    revealing: Option<(DiffSide, usize)>,
    query: Option<FindQuery>,
    hits: Rc<Hits>,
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
    /// The width last drawn, which bounds the split.
    width: Rc<Cell<Pixels>>,
    split: split::Split,
}

impl EventEmitter<DiffCaret> for DiffView {}
impl EventEmitter<DiffLineAction> for DiffView {}

find_host!(
    DiffView,
    |view, query, cx| view.find(&query, cx),
    |view, window, cx| window.focus(&view.focus, cx),
    |_| false,
    |_, _, _, _, _| {}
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
        let (original, modified): (SharedString, SharedString) = (original.into(), modified.into());
        let mut view = Self {
            original,
            modified,
            language,
            number_digits: 0,
            drawn: Vec::new(),
            state: None,
            preparing: None,
            releasing: false,
            highlighting: None,
            shown: Vec::new(),
            alone: Vec::new(),
            inked: Rc::default(),
            glyph_margin: true,
            fixed_font: false,
            wrap: false,
            landing: None,
            revealing: None,
            query: None,
            hits: Rc::default(),
            walk: Walk::default(),
            focus: cx.focus_handle(),
            caret: None,
            inline: false,
            anchors: Vec::new(),
            change: None,
            boxes: probes::Boxes::default(),
            blame: None,
            panel: None,
            marks: Rc::default(),
            hovered: None,
            height: Rc::default(),
            width: Rc::default(),
            split: split::Split::new(cx),
        };
        view.compare(cx);
        view
    }

    /// Drops the room before the original numbers, as the web's review diff does.
    pub fn without_glyph_margin(mut self) -> Self {
        self.glyph_margin = false;
        self
    }

    /// Swaps the texts under the view: what the host drew over it, the find and the reader's
    /// place stay.
    pub fn set_texts(
        &mut self,
        original: impl Into<SharedString>,
        modified: impl Into<SharedString>,
        cx: &mut Context<Self>,
    ) {
        let top = self.state.as_ref().and_then(|state| {
            let at = state.read(cx).top_visible_line(DiffSide::Modified)?;
            (at.line() > 1).then(|| (DiffSide::Modified, at.line()))
        });
        self.revealing = self.revealing.or(top);
        self.original = original.into();
        self.modified = modified.into();
        self.change = None;
        self.compare(cx);
    }

    fn compare(&mut self, cx: &mut Context<Self>) {
        let (original, modified) = (self.original.clone(), self.modified.clone());
        let language = self.language;
        let lines = original.lines().count().max(modified.lines().count()) + 1;
        self.number_digits = lines.ilog10() + 1;
        // Only a build that records marks reads them.
        if kira_ui::mark::RECORDING {
            self.drawn = drawn(&original, &modified);
        }
        if original.len() + modified.len() <= INLINE_BYTES {
            self.show(prepare(&original, &modified, language), cx);
            return;
        }
        let work = cx.background_spawn(async move { prepare(&original, &modified, language) });
        self.preparing = Some(cx.spawn(async move |this, cx| {
            let prepared = work.await;
            this.update(cx, |this, cx| this.show(prepared, cx)).ok();
        }));
    }

    /// Takes the comparison in, and does what was asked for while it ran.
    fn show(&mut self, prepared: Prepared, cx: &mut Context<Self>) {
        self.preparing = None;
        self.releasing = self.original.len() + self.modified.len() > INLINE_BYTES;
        self.anchors = prepared.anchors;
        self.shown = prepared.shown;
        self.alone = prepared.alone;
        self.inked = Rc::new(prepared.inked);
        let mode = match self.inline {
            true => DiffMode::Unified,
            false => DiffMode::Split,
        };
        // Equal sides have nothing to fold around.
        let context = (self.original != self.modified).then_some(CONTEXT_LINES);
        self.state = prepared.files.map(|files| match self.state.take() {
            Some(state) => {
                state.update(cx, |state, cx| {
                    state.set_files(files, cx);
                    state.set_context_lines(context, cx);
                });
                state
            }
            None => cx.new(|cx| {
                DiffState::new(files, cx)
                    .with_mode(mode)
                    .with_context_lines(context)
                    .with_min_collapsed_lines(FOLDED_LINES)
                    // The web diff editor marks changed characters.
                    .with_inline_unit(Some(DiffInlineUnit::Character))
            }),
        });
        self.highlighting = self
            .state
            .as_ref()
            .map(|state| cx.observe(state, Self::release_highlighted));
        self.unfold(marked(&self.marks), cx);
        if let Some(query) = self.query.clone() {
            self.find(&query, cx);
        }
        if let Some(last) = self.landing.take() {
            self.land(last, cx);
        }
        if let Some((side, line)) = self.revealing.take() {
            self.reveal_line(side, line, cx);
        }
        cx.notify();
    }

    /// The library highlights after the first draw; what that and the comparison freed is
    /// released once, when it is in.
    fn release_highlighted(&mut self, state: Entity<DiffState>, cx: &mut Context<Self>) {
        if self.releasing && state.read(cx).is_presented() {
            self.releasing = false;
            kira_core::heap::release_freed(cx);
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
        let shown = marked(&self.marks);
        let fresh: Vec<usize> = marked(&marks).difference(&shown).copied().collect();
        self.marks = Rc::new(marks);
        self.unfold(fresh, cx);
        cx.notify();
    }

    fn unfold(&self, lines: impl IntoIterator<Item = usize>, cx: &mut Context<Self>) {
        if let (Some(state), Some(path)) = (self.state.clone(), self.path(cx)) {
            state.update(cx, |state, cx| {
                for line in lines {
                    let at = DiffLinePosition::new(path.clone(), DiffSide::Modified, line);
                    state.unfold_line(&at, cx);
                }
            });
        }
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

    /// Whether a change lies beyond the current one, or may once the texts are compared.
    pub fn can_step_change(&self, forward: bool) -> bool {
        self.preparing.is_some() || self.next_change(forward).is_some()
    }

    /// Moves the caret to the next or previous change; `false` when none is left that way.
    pub fn step_change(&mut self, forward: bool, cx: &mut Context<Self>) -> bool {
        // The changes are not known yet, so a host must not move on past this file.
        if self.preparing.is_some() {
            return true;
        }
        let next = self.next_change(forward);
        if let Some(at) = next {
            self.show_change(at, cx);
        }
        next.is_some()
    }

    /// Goes to the first change, or the last.
    pub fn land(&mut self, last: bool, cx: &mut Context<Self>) {
        if self.preparing.is_some() {
            self.landing = Some(last);
            return;
        }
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
        if self.preparing.is_some() {
            self.revealing = Some((side, line));
            return;
        }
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
        let last = monaco_lines(text).lines().count().max(1);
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
        self.query = Some(query.clone());
        let found = hits(&self.original, &self.modified, &self.shown, query);
        self.hits = Rc::new(Hits::new(found));
        let spans = self.hits.all.iter().map(|hit| hit.span.clone()).collect();
        self.walk = Walk::new(spans, 0);
        self.walk.current = 0;
        // A match inside folded lines has to show.
        if let Some(state) = self.state.as_ref().filter(|_| !self.hits.all.is_empty()) {
            state.update(cx, DiffState::expand_unchanged);
        }
        self.reveal(cx);
    }

    pub fn clear_find(&mut self, cx: &mut Context<Self>) {
        self.query = None;
        self.hits = Rc::default();
        self.walk = Walk::default();
        cx.notify();
    }

    /// Opens the find bar, or focuses it.
    fn open_find(&mut self, _: &Find, window: &mut Window, cx: &mut Context<Self>) {
        self.open_search(window, cx);
    }

    /// Opens the find bar, for a host that answers the app's Find.
    pub fn open_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        open_panel(self, "", false, window, cx);
    }

    /// F3: steps the open bar, or opens it.
    fn find_jump(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !self.step_open_bar(forward, cx) {
            self.open_search(window, cx);
        }
    }

    fn position(&self, hit: &Hit, cx: &Context<Self>) -> Option<DiffLinePosition> {
        let path = self.path(cx)?;
        Some(DiffLinePosition::new(path, hit.side, hit.line))
    }

    fn reveal(&mut self, cx: &mut Context<Self>) {
        let target = self
            .hits
            .all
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
                .pl(px(DIFF_FOLD_INSET))
                .text_color(colours::FG_MUTED.hsla())
                .child(kira_ui::mark::text(blame.clone()));
            mark("editor-blame", text)
        })
    }

    /// For the diffs the web passes no font family: Monaco's own face, whatever the setting.
    #[must_use]
    pub fn with_fixed_font(mut self) -> Self {
        self.fixed_font = true;
        self
    }

    /// For the diffs the web draws with `MonacoDiff`, which wraps; its other two diffs scroll.
    #[must_use]
    pub fn wrapped(mut self) -> Self {
        self.wrap = true;
        self
    }

    fn face(&self) -> SharedString {
        match self.fixed_font {
            true => kira_ui::style::code_font(),
            false => kira_ui::style::data_font(),
        }
    }

    /// The gutter, fills and filler of the web's diff editor.
    fn look(&self, window: &Window, cx: &Context<Self>) -> DiffLook {
        // Monaco's columns: five characters at least, a glyph margin one line high.
        let room = f32::from(u8::try_from(self.number_digits.max(5)).unwrap_or(u8::MAX));
        let size = cx.theme().mono_font_size;
        DiffLook {
            number_width: crate::view::digit_width(self.face(), window, cx) * room,
            original_lead: if self.glyph_margin {
                size * 1.5
            } else {
                px(0.)
            },
            sign_width: px(DIFF_SIGN_W),
            sign: colours::DIFF_SIGN.hsla(),
            removed_line: colours::DIFF_REMOVED_LINE.hsla(),
            added_line: colours::DIFF_ADDED_LINE.hsla(),
            removed_text: colours::DIFF_REMOVED_TEXT.hsla(),
            added_text: colours::DIFF_ADDED_TEXT.hsla(),
            filler: colours::DIFF_FILLER.hsla(),
            overview: Some(DiffOverview {
                lane: px(DIFF_RULER_LANE_W),
                removed: colours::DIFF_REMOVED_TEXT
                    .alpha_times(RULER_STRENGTH)
                    .hsla(),
                added: colours::DIFF_ADDED_TEXT.alpha_times(RULER_STRENGTH).hsla(),
            }),
        }
    }

    /// Monaco fills a line one side alone has with the changed-text colour as well.
    fn filled(&self, path: &SharedString) -> Vec<DiffDecoration> {
        let fill = |side| match side {
            DiffSide::Original => colours::DIFF_REMOVED_TEXT.hsla(),
            DiffSide::Modified => colours::DIFF_ADDED_TEXT.hsla(),
        };
        self.alone
            .iter()
            .map(|&(side, first, last)| {
                let lines = DiffLineRange::new(path.clone(), side, first, last);
                DiffDecoration::new(lines).with_background(fill(side))
            })
            .collect()
    }

    /// Has the diff report its boxes, in a build that records marks.
    fn reporting(&self, diff: Diff) -> Diff {
        if !kira_ui::mark::RECORDING {
            return diff;
        }
        let boxes = self.boxes.clone();
        diff.on_box_layout(move |at, _, _| boxes.borrow_mut().push(at.clone()))
    }
}

impl Render for DiffView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        for run in &self.drawn {
            kira_ui::mark::painted(run);
        }
        let body = div().id("diff-editor").size_full().relative();
        let ratio = self.split.ratio(self.width.get());
        let grip = self.split_grip(cx);
        let probes = (kira_ui::mark::RECORDING && self.state.is_some()).then(|| {
            let sides = probes::Sides {
                original: self.original.clone(),
                modified: self.modified.clone(),
                inline: self.inline,
                split: ratio,
                active: match self.caret {
                    Some(DiffCaret::Modified(line)) => Some(line),
                    _ => None,
                },
                marks: self.marks.clone(),
                offered: marks::offered(&self.marks, self.hovered),
                ink: cx.theme().foreground,
                number_ink: cx.theme().muted_foreground,
            };
            probes::overlay(self.boxes.clone(), sides)
        });
        let view = cx.entity();
        let hovering = view.clone();
        let diff = self.state.as_ref().map(|state| {
            let diff = self.reporting(self.suffixed(Diff::new(state), cx));
            let diff = diff.look(self.look(window, cx));
            match self.path(cx) {
                Some(path) => {
                    let diff = diff.decorations(self.filled(&path));
                    let held = &self.marks;
                    marks::apply(diff, held, self.hovered, &path, self.inline, &view)
                }
                None => diff,
            }
        });
        let body = match diff {
            Some(diff) => body.child(
                diff.font_family(self.face())
                    // As the web's editor, which has no file or hunk header.
                    .header_visible(false)
                    .split_ratio(ratio)
                    // Monaco draws no box of its own.
                    .border_0()
                    .rounded_none()
                    .soft_wrap(self.wrap)
                    // One hunk holds the whole file, so this draws no row above it.
                    .hunk_separator(DiffHunkSeparator::LineInfo)
                    .line_span_highlights({
                        let (inked, hits) = (self.inked.clone(), self.hits.clone());
                        let current = self.walk.current;
                        move |at| highlights(&inked, &hits, current, at)
                    })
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
            None if self.preparing.is_some() => {
                let due = delayed("diff-preparing", true, window, cx);
                body.children(due.then(|| spinner(24.0, SpinnerIcon::Loading, None)))
            }
            // Two empty sides.
            None => body.child(div().child(self.modified.clone())),
        };
        let (height, width) = (self.height.clone(), self.width.clone());
        let measure = canvas(
            move |bounds, _, _| {
                height.set(bounds.size.height);
                width.set(bounds.size.width);
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full();
        let body = body
            .child(measure)
            .children(probes)
            .children(grip)
            .on_drag_move(cx.listener(Self::drag_split))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, event: &MouseDownEvent, _, cx| {
                    this.ask_menu(event.position, cx)
                }),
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
            .on_action(
                cx.listener(|this, _: &FindNext, window, cx| this.find_jump(true, window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &FindPrevious, window, cx| this.find_jump(false, window, cx)),
            )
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
        let (original, modified) = ("a\nb a\nc\n", "a\nxx\nc a\n");
        let shown = prepare(original, modified, EditorLanguage::Text).shown;
        let found: Vec<_> = hits(original, modified, &shown, &query)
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
