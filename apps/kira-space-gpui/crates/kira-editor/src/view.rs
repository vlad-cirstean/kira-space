//! The editor view.

use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, App, AppContext as _, AvailableSpace, Bounds, ClipboardItem, Context, Div, Entity,
    EventEmitter, Focusable as _, FontWeight, Global, HighlightStyle, InteractiveElement as _,
    IntoElement, KeyBinding, KeyDownEvent, ParentElement as _, Pixels, Render, Role, SharedString,
    Styled as _, Subscription, TextAlign, TextRun, WeakEntity, Window, actions, canvas, div, point,
    px, size as size_of,
};
use gpui_component::highlighter::{Diagnostic, DiagnosticSeverity, SyntaxHighlighter};
use gpui_component::input::{
    CompletionLook, Copy, Cut, EditorState, Enter, Escape, GutterStyle, IndentInline, InputEvent,
    InputHighlighterFactory, Paste, PopoverPart, RangeDecoration, RangeDecorationCollection,
    RangeDecorationStyle, Redo, Rope, RopeExt as _, ShowCompletions, TabSize, highlight_characters,
    set_completion_look, set_popover_decorator,
};
use gpui_component::{ActiveTheme as _, Sizable as _, Size};
use kira_ui::controls::DATA_FONT;
use kira_ui::mark::mark;
use kira_ui::overlay::{DelayedTooltip as _, tooltip_card, tooltip_of};
use kira_ui::scale;
use kira_ui::search_match;
use kira_ui::style::unpainted;
use kira_ui::timer::Debounce;
use kira_ui::tokens::colours;
use kira_ui::tokens::{lengths, monaco as monaco_ink};
use lsp_types::CompletionItemKind;

use crate::edit::{self, Edit, LineEdit};
use crate::find::{self, FindQuery, Walk};
use crate::find_panel::{self, FindHost as _, FindPanel, find_host, open_panel};
use crate::highlight;
use crate::lsp::{Completer, Hoverer};
use crate::monaco;
use kira_ui::forms::{Tint, tint_layer};

use crate::{CompletionSource, Diagnostics, EditorLanguage, HoverSource, Severity};

/// The top padding the input gives itself at its default size.
const VIEWER_INSET: f32 = kira_ui::tokens::lengths::S_4;
/// How long typing rests before the document is linted again.
const LINT_DELAY: Duration = Duration::from_millis(250);

actions!(
    kira_editor,
    [
        ToggleComment,
        MoveLineUp,
        MoveLineDown,
        AddNextOccurrence,
        SelectAllOccurrences,
        DeleteLine,
        CopyLineUp,
        CopyLineDown,
        Find,
        FindNext,
        FindPrevious,
        FindReplace
    ]
);

/// The key context of the wrapper around the library's "Input".
const CONTEXT: &str = "KiraEditor";

struct Keys;

impl Global for Keys {}

const FOUND_MARGIN: usize = 200;
/// Space between a line's end and its blame.
const BLAME_GAP: Pixels = px(scale::BLAME_GAP);
/// Between a line number and its line, as on web.
const GUTTER_GAP: Pixels = px(scale::GUTTER_GAP);

/// Find, comment, next occurrence and redo under the platform's main modifier. `KeyBinding::new`
/// reads no `secondary-`.
const MAIN_KEYS: [&str; 4] = if cfg!(target_os = "macos") {
    ["cmd-f", "cmd-/", "cmd-d", "cmd-shift-z"]
} else {
    ["ctrl-f", "ctrl-/", "ctrl-d", "ctrl-shift-z"]
};

/// Monaco's gutter: the numbers end five characters from the edge and the text starts
/// `GUTTER_GAP` after them. The library adds its own inset before the column.
fn gutter(face: SharedString, window: &Window, cx: &App) -> GutterStyle {
    const INSET: Pixels = px(lengths::S_3);
    GutterStyle::default()
        .with_gap(GUTTER_GAP)
        .with_min_number_width(digit_width(face, window, cx) * scale::GUTTER_DIGITS - INSET)
}

/// The width of one digit of the code face.
pub(crate) fn digit_width(face: SharedString, window: &Window, cx: &App) -> Pixels {
    let text = window.text_system();
    let font = gpui::font(face);
    text.layout_width(text.resolve_font(&font), cx.theme().mono_font_size, '0')
}

/// The runs of `all` over the line of `len` bytes at `start`, from the line's own start.
fn line_runs(
    all: &[(Range<usize>, HighlightStyle)],
    start: usize,
    len: usize,
) -> Vec<(Range<usize>, HighlightStyle)> {
    let first = all.partition_point(|(range, _)| range.end <= start);
    all[first..]
        .iter()
        .take_while(|(range, _)| range.start < start + len)
        .map(|(range, style)| {
            let from = range.start.max(start) - start;
            (from..range.end.min(start + len) - start, *style)
        })
        .collect()
}

/// `range` cut at each line break.
fn per_line(text: &str, range: Range<usize>) -> impl Iterator<Item = Range<usize>> {
    let mut at = range.start;
    let lines = text.get(range).unwrap_or_default().split('\n');
    lines.map(move |line| {
        let start = at;
        at += line.len() + 1;
        start..start + line.len()
    })
}

/// The element with unseen text over it: the library shapes the popover's text itself, and no
/// mark records it.
fn read_as(element: AnyElement, texts: impl IntoIterator<Item = SharedString>) -> Div {
    let texts = texts.into_iter().filter(|_| kira_ui::mark::RECORDING);
    div().relative().child(element).children(texts.map(|text| {
        div()
            .absolute()
            .top_0()
            .left_0()
            .whitespace_nowrap()
            .text_color(kira_ui::mark::unseen())
            .child(kira_ui::mark::text(text))
    }))
}

/// Monaco's glyph of a completion kind, in its colour.
fn kind_icon(kind: Option<CompletionItemKind>) -> AnyElement {
    let (name, ink) = match kind {
        Some(CompletionItemKind::VARIABLE) => ("symbol-variable", monaco_ink::SYMBOL_VARIABLE),
        Some(CompletionItemKind::METHOD | CompletionItemKind::FUNCTION) => {
            ("symbol-method", monaco_ink::SYMBOL_METHOD)
        }
        Some(CompletionItemKind::CLASS) => ("symbol-class", monaco_ink::SYMBOL_CLASS),
        Some(CompletionItemKind::KEYWORD) => ("symbol-keyword", colours::FG),
        Some(CompletionItemKind::PROPERTY) => ("symbol-property", colours::FG),
        _ => ("symbol-key", colours::FG),
    };
    kira_ui::icon::icon(name).ink(ink.hsla()).into_any_element()
}

/// The marks of the library's completion menu and hover card.
fn mark_popover(part: PopoverPart, element: AnyElement) -> AnyElement {
    match part {
        PopoverPart::CompletionMenu => mark("suggest-widget", element).into_any_element(),
        PopoverPart::CompletionRow {
            label,
            detail,
            selected,
        } => {
            let name = label.clone();
            let texts = [Some(label), detail].into_iter().flatten();
            mark("editor-list-row", read_as(element, texts))
                .role(Role::ListBoxOption, name)
                .selected(selected)
                .into_any_element()
        }
        PopoverPart::Hover { text } => {
            let text = crate::lsp::plain(&text).into();
            mark("editor-hover", read_as(element, [text])).into_any_element()
        }
    }
}

/// Binds the keys and registers the grammar once, at the first editor.
pub(crate) fn init(cx: &mut App) {
    if cx.has_global::<Keys>() {
        return;
    }
    cx.set_global(Keys);
    highlight::register_json();
    set_popover_decorator(cx, Rc::new(mark_popover));
    set_completion_look(
        cx,
        CompletionLook {
            width: px(scale::SUGGEST_W),
            // The editor's line, as Monaco's rows are.
            row_height: px(scale::SUGGEST_ROW_H),
            rows: scale::SUGGEST_ROWS,
            icon: kind_icon,
            matched: HighlightStyle {
                color: Some(colours::SYNTAX_FUNCTION.hsla()),
                font_weight: Some(FontWeight::BOLD),
                ..Default::default()
            },
        },
    );
    let context = Some("KiraEditor > Input");
    let [find, comment, next, redo] = MAIN_KEYS;
    let (replace, delete, every) = if cfg!(target_os = "macos") {
        ("cmd-alt-f", "cmd-shift-k", "cmd-shift-l")
    } else {
        ("ctrl-h", "ctrl-shift-k", "ctrl-shift-l")
    };
    // Monaco's own on Linux, where Shift+Alt with an arrow adds a cursor.
    let (up, down) = if cfg!(target_os = "linux") {
        ("ctrl-shift-alt-up", "ctrl-shift-alt-down")
    } else {
        ("shift-alt-up", "shift-alt-down")
    };
    let finds = [
        context,
        Some(find_panel::CONTEXT),
        Some(crate::diff::CONTEXT),
    ];
    let steps = [("f3", "shift-f3"), ("cmd-g", "cmd-shift-g")];
    let steps = &steps[..if cfg!(target_os = "macos") { 2 } else { 1 }];
    for context in finds {
        for (next, previous) in steps {
            cx.bind_keys([
                KeyBinding::new(next, FindNext, context),
                KeyBinding::new(previous, FindPrevious, context),
            ]);
        }
    }
    cx.bind_keys([
        KeyBinding::new(replace, FindReplace, context),
        KeyBinding::new(replace, FindReplace, Some(find_panel::CONTEXT)),
        KeyBinding::new(delete, DeleteLine, context),
        KeyBinding::new(every, SelectAllOccurrences, context),
        KeyBinding::new(up, CopyLineUp, context),
        KeyBinding::new(down, CopyLineDown, context),
        KeyBinding::new(find, Find, context),
        KeyBinding::new(find, Find, Some(find_panel::CONTEXT)),
        KeyBinding::new(find, Find, Some(crate::diff::CONTEXT)),
        KeyBinding::new("up", crate::diff::CaretUp, Some(crate::diff::CONTEXT)),
        KeyBinding::new("down", crate::diff::CaretDown, Some(crate::diff::CONTEXT)),
        KeyBinding::new(comment, ToggleComment, context),
        KeyBinding::new("alt-up", MoveLineUp, context),
        KeyBinding::new("alt-down", MoveLineDown, context),
        KeyBinding::new(next, AddNextOccurrence, context),
        KeyBinding::new(redo, Redo, context),
        KeyBinding::new("ctrl-space", ShowCompletions, context),
    ]);
}

impl EditorOptions {
    /// What the web's `CodeTextEditor` draws: it always wraps, and passes no font family.
    pub fn code_text() -> Self {
        Self {
            wrap: Wrap::On,
            fixed_font: true,
            auto_close: true,
            ..Self::default()
        }
    }
}

/// How an editor breaks long lines.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Wrap {
    /// By the Appearance word wrap, as the web's `MonacoHost`.
    #[default]
    Setting,
    On,
    Off,
}

impl Wrap {
    fn on(self) -> bool {
        match self {
            Self::Setting => kira_ui::style::word_wrap(),
            Self::On => true,
            Self::Off => false,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EditorOptions {
    pub language: EditorLanguage,
    /// The accessible name.
    pub label: SharedString,
    pub readonly: bool,
    /// Blends into its surface: no border or background of its own.
    pub flush: bool,
    pub wrap: Wrap,
    /// Draws in Monaco's own face, whatever the data font: the web's editors that pass no
    /// family.
    pub fixed_font: bool,
    /// Types the closing bracket or quote with the opening one.
    pub auto_close: bool,
}

/// Marks clipboard text taken as whole lines.
const WHOLE_LINE: &str = "kira-editor-line";
/// Monaco's `multiCursorLimit`.
const MOST_CARETS: usize = 10_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditorEvent {
    /// The user changed the text. A `set_text` does not count.
    Changed,
    /// The caret moved, to this offset.
    Cursor(usize),
    Focus,
    Blur,
}

/// The ranges of a document to light, read again on every draw.
pub type Tints = Rc<dyn Fn(&str) -> Vec<Tint>>;

/// The line probe's parse of the document, redone when the text or the language changes: a parse
/// per frame outlasts a spec on a large body.
struct Probed {
    language: EditorLanguage,
    text: Rope,
    highlighter: SyntaxHighlighter,
    marks: Vec<monaco::Mark>,
}

impl Probed {
    fn current<'a>(
        slot: &'a mut Option<Self>,
        language: EditorLanguage,
        text: &Rope,
    ) -> &'a mut Self {
        let held = match slot.take() {
            Some(held) if held.language == language && held.text == *text => held,
            stale => {
                let mut highlighter = match stale {
                    Some(stale) if stale.language == language => stale.highlighter,
                    _ => SyntaxHighlighter::new(language.highlighter().name()),
                };
                crate::reparse(&mut highlighter, text);
                // The library shapes lines past the view too, a restored scroll's among them.
                let whole = text.to_string();
                kira_ui::mark::painted(&whole);
                Self {
                    language,
                    text: text.clone(),
                    highlighter,
                    marks: monaco::marks(language, &whole),
                }
            }
        };
        slot.insert(held)
    }
}

fn factory(language: EditorLanguage) -> InputHighlighterFactory {
    match language {
        EditorLanguage::Redis => highlight::redis_factory(),
        _ => monaco::factory(language),
    }
}

/// One document in a code editor.
pub struct Editor {
    state: Entity<EditorState>,
    options: EditorOptions,
    /// Whether long lines break now.
    wrapped: bool,
    /// The text of the last `set_text`, whose change event is not the user's.
    synced: Option<SharedString>,
    /// The document as of its last change, for the mark.
    text: SharedString,
    cursor: usize,
    diagnostics: Option<Rc<dyn Diagnostics>>,
    /// What the library underlines now, for the probe.
    problems: Vec<(Range<usize>, Severity)>,
    lint: Debounce<Self>,
    query: FindQuery,
    /// The find bar, while open.
    panel: Option<(Entity<FindPanel>, Subscription)>,
    walk: Walk,
    found: RangeDecorationCollection,
    /// The bracket pair and the occurrences marked around the caret.
    around: RangeDecorationCollection,
    /// The selection `around` was drawn for.
    marked: Option<Range<usize>>,
    /// The selections Add Next Occurrence left when it started at a bare caret: while they stand,
    /// only whole words match, as in Monaco.
    word_run: Option<Vec<(Range<usize>, bool)>>,
    /// A replace waits for the change it made, to show the next match.
    follow: bool,
    /// The lines whose matches are decorated.
    decorated: [Range<usize>; 2],
    blame: Option<SharedString>,
    /// What a hover over the blame says.
    blame_hint: Option<SharedString>,
    /// Where the blame was last painted, from the editor's corner.
    blame_at: Rc<Cell<Option<Bounds<Pixels>>>>,
    tints: Option<Tints>,
    /// The web's repository file viewer keeps Monaco's line highlight and folding.
    file_viewer: bool,
    line_numbers: bool,
    probed: Rc<RefCell<Option<Probed>>>,
    _subscriptions: [Subscription; 2],
}

impl EventEmitter<EditorEvent> for Editor {}

find_host!(
    Editor,
    |view, query, cx| view.find(query, cx),
    |view, window, cx| view.focus(window, cx),
    |view| !view.options.readonly,
    |view, with, all, window, cx| view.replace_match(with, all, window, cx)
);

impl Editor {
    /// An empty editable code editor of a form, named `label`.
    pub fn empty(
        language: EditorLanguage,
        label: SharedString,
        window: &mut Window,
        cx: &mut App,
    ) -> Entity<Self> {
        let options = EditorOptions {
            language,
            label,
            ..EditorOptions::code_text()
        };
        Self::new(options, String::new(), window, cx)
    }

    pub fn new(
        options: EditorOptions,
        text: impl Into<SharedString>,
        window: &mut Window,
        cx: &mut App,
    ) -> Entity<Self> {
        init(cx);
        let (language, wrap, text) = (options.language, options.wrap.on(), text.into());
        let auto_close = options.auto_close;
        let narrow = options.fixed_font;
        let shown = text.clone();
        let state = cx.new(|cx| {
            // The library's own search matches literals only; `open_find` replaces it.
            EditorState::new(window, cx)
                .language(language.highlighter().name())
                .searchable(false)
                .auto_close(auto_close)
                .folding(false)
                .soft_wrap(wrap)
                .tab_size(tab_size(&text, narrow))
                .default_value(text)
        });
        let (found, around) = state.update(cx, |state, cx| {
            state.set_highlighter_factory(factory(language), cx);
            (
                state.create_range_decorations_collection(Vec::new(), cx),
                state.create_range_decorations_collection(Vec::new(), cx),
            )
        });
        cx.new(|cx| {
            let changes = cx.subscribe(&state, Self::on_input);
            let moves = cx.observe(&state, |this: &mut Self, state, cx| {
                let cursor = state.read(cx).cursor();
                if cursor != this.cursor {
                    this.cursor = cursor;
                    cx.emit(EditorEvent::Cursor(cursor));
                }
                this.mark_around(cx);
            });
            Self {
                state,
                options,
                wrapped: wrap,
                synced: None,
                text: shown,
                cursor: 0,
                diagnostics: None,
                problems: Vec::new(),
                lint: Debounce::new(LINT_DELAY),
                query: FindQuery::default(),
                panel: None,
                walk: Walk::default(),
                found,
                around,
                marked: None,
                word_run: None,
                follow: false,
                decorated: Default::default(),
                blame: None,
                blame_hint: None,
                blame_at: Rc::default(),
                tints: None,
                file_viewer: false,
                line_numbers: true,
                probed: Rc::default(),
                _subscriptions: [changes, moves],
            }
        })
    }

    /// The family it draws in.
    fn face(&self) -> SharedString {
        match self.options.fixed_font {
            true => kira_ui::style::code_font(),
            false => DATA_FONT.into(),
        }
    }

    fn on_input(&mut self, state: Entity<EditorState>, event: &InputEvent, cx: &mut Context<Self>) {
        match event {
            InputEvent::Change => {
                self.text = state.read(cx).value();
                self.word_run = None;
                if self.synced.take().as_ref() != Some(&self.text) {
                    cx.emit(EditorEvent::Changed);
                }
                // The library drops the set on every change.
                self.problems.clear();
                self.lint.call(cx, Self::diagnose);
                self.search(cx);
                if std::mem::take(&mut self.follow) {
                    self.reveal(cx);
                }
                if let Some((panel, _)) = &self.panel {
                    let (counter, none) = (self.find_counter(), self.walk.matches.is_empty());
                    panel.update(cx, |panel, cx| panel.set_counter(counter, none, cx));
                }
                self.marked = None;
                self.mark_around(cx);
                cx.notify();
            }
            InputEvent::Focus => cx.emit(EditorEvent::Focus),
            InputEvent::Blur => cx.emit(EditorEvent::Blur),
            InputEvent::PressEnter { .. } => {}
        }
    }

    /// Marks every match of `query` and selects the first from the caret. An expression that does
    /// not compile matches nothing.
    pub fn find(&mut self, query: FindQuery, cx: &mut Context<Self>) {
        let matches = query.matches(&self.text).unwrap_or_default();
        self.query = query;
        self.walk = Walk::new(matches, self.selection(cx).start);
        self.reveal(cx);
    }

    pub fn clear_find(&mut self, cx: &mut Context<Self>) {
        self.query = FindQuery::default();
        self.walk = Walk::default();
        self.decorate(cx);
    }

    /// The matches of the query over a changed text, without moving the caret.
    fn search(&mut self, cx: &mut Context<Self>) {
        if self.query.text.is_empty() {
            return;
        }
        let matches = self.query.matches(&self.text).unwrap_or_default();
        self.walk = Walk::new(matches, self.cursor(cx));
        self.decorate(cx);
    }

    /// Marks the caret's bracket pair and the other places of the selection or caret word.
    fn mark_around(&mut self, cx: &mut Context<Self>) {
        const MOST: usize = 1 << 20;
        let selection = self.selection(cx);
        if self.marked.as_ref() == Some(&selection) {
            return;
        }
        self.marked = Some(selection.clone());
        let mut marks = Vec::new();
        // The state's own text: `self.text` is one change behind while the change event is queued.
        let state = self.state.read(cx);
        if state.text().len() <= MOST {
            let text = state.value();
            if selection.is_empty() {
                for at in edit::bracket_pair(&text, selection.start)
                    .into_iter()
                    .flatten()
                {
                    let frame = RangeDecoration::new(at..at + 1)
                        .with_style(RangeDecorationStyle::Frame)
                        .with_color(colours::FG_MUTED.hsla());
                    marks.push(frame);
                }
            }
            for range in edit::occurrences(&text, &selection) {
                let fill = RangeDecoration::new(range)
                    .with_style(RangeDecorationStyle::Fill)
                    .with_color(colours::SELECT.hsla());
                marks.push(fill);
            }
        }
        self.around.set(marks, cx);
    }

    /// Writes `with` over the current match, or over every one as one undo step.
    fn replace_match(
        &mut self,
        with: &str,
        all: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(at) = self.walk.at().cloned() else {
            return;
        };
        if self.options.readonly {
            return;
        }
        let (query, matches) = (self.query.clone(), self.walk.matches.clone());
        if all {
            let cursor = self.cursor(cx);
            self.edit(window, cx, |text, _| {
                find::replace_all(&query, text, &matches, with, cursor)
            });
            return;
        }
        // The first press only shows what the next one replaces.
        if self.selection(cx) != at {
            return self.reveal(cx);
        }
        self.follow = true;
        self.edit(window, cx, |text, _| {
            let new = find::replacements(&query, text, std::slice::from_ref(&at), with).pop()?;
            let end = at.start + new.len();
            Some(Edit {
                range: at,
                select: end..end,
                text: new,
            })
        });
    }

    /// F3: steps the open bar, or finds the selection or caret word from where it is.
    fn find_jump(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.step_open_bar(forward, cx) {
            return;
        }
        let Some((text, held)) = self.held_or_word(cx) else {
            return;
        };
        let needle = FindQuery {
            text: text[held.clone()].to_owned(),
            ..FindQuery::default()
        };
        let matches = needle.matches(&text).unwrap_or_default();
        let next = match forward {
            true => matches.iter().find(|m| m.start >= held.end),
            false => matches.iter().rev().find(|m| m.end <= held.start),
        };
        let wrapped = if forward {
            matches.first()
        } else {
            matches.last()
        };
        if let Some(next) = next.or(wrapped).cloned() {
            self.set_selection(next, cx);
        }
        open_panel(self, &needle.text, false, window, cx);
        // The keys stay in the document, as Monaco keeps them.
        self.focus(window, cx);
    }

    fn find_next(&mut self, _: &FindNext, window: &mut Window, cx: &mut Context<Self>) {
        self.find_jump(true, window, cx);
    }

    fn find_previous(&mut self, _: &FindPrevious, window: &mut Window, cx: &mut Context<Self>) {
        self.find_jump(false, window, cx);
    }

    fn open_replace(&mut self, _: &FindReplace, window: &mut Window, cx: &mut Context<Self>) {
        let selection = self.selection(cx);
        let selected = self.text(cx)[selection].to_owned();
        open_panel(self, &selected, true, window, cx);
    }

    /// The text with the selection, or the caret's word where nothing is selected.
    fn held_or_word(&self, cx: &App) -> Option<(SharedString, Range<usize>)> {
        let text = self.text(cx);
        let held = self.selection(cx);
        let held = match held.is_empty() {
            true => edit::word_at(&text, held.start)?,
            false => held,
        };
        Some((text, held))
    }

    /// The carets, where nothing is selected.
    fn bare_carets(&self, cx: &App) -> Option<Vec<usize>> {
        let selections = self.state.read(cx).selections();
        selections
            .iter()
            .all(|(range, _)| range.is_empty())
            .then(|| selections.iter().map(|(range, _)| range.start).collect())
    }

    /// Copy with nothing selected takes the caret's line, as Monaco.
    fn copy_line(&mut self, _: &Copy, window: &mut Window, cx: &mut Context<Self>) {
        self.take_line(window, cx);
    }

    fn cut_line(&mut self, _: &Cut, window: &mut Window, cx: &mut Context<Self>) {
        if self.take_line(window, cx) {
            self.edit_all(window, cx, edit::delete_lines);
        }
    }

    /// Writes the caret lines to the clipboard; false where the selection is what to take.
    fn take_line(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(carets) = self.bare_carets(cx) else {
            return false;
        };
        if !self.state.focus_handle(cx).is_focused(window) {
            return false;
        }
        cx.stop_propagation();
        let line = edit::line_text(&self.text(cx), &carets);
        cx.write_to_clipboard(ClipboardItem::new_string_with_metadata(
            line,
            WHOLE_LINE.to_owned(),
        ));
        true
    }

    /// A line taken with nothing selected goes back as a line, above the caret's.
    fn paste_line(&mut self, _: &Paste, window: &mut Window, cx: &mut Context<Self>) {
        let one_caret = self.bare_carets(cx).is_some_and(|carets| carets.len() == 1);
        if !one_caret || !self.state.focus_handle(cx).is_focused(window) {
            return;
        }
        let Some(line) = cx
            .read_from_clipboard()
            .filter(|item| item.metadata().is_some_and(|mark| mark == WHOLE_LINE))
            .and_then(|item| item.text())
        else {
            return;
        };
        cx.stop_propagation();
        self.edit(window, cx, |text, caret| {
            Some(edit::paste_lines(text, caret.start, line))
        });
    }

    fn delete_line(&mut self, _: &DeleteLine, window: &mut Window, cx: &mut Context<Self>) {
        self.edit_all(window, cx, edit::delete_lines);
    }

    fn copy_up(&mut self, _: &CopyLineUp, window: &mut Window, cx: &mut Context<Self>) {
        self.duplicate(false, window, cx);
    }

    fn copy_down(&mut self, _: &CopyLineDown, window: &mut Window, cx: &mut Context<Self>) {
        self.duplicate(true, window, cx);
    }

    fn duplicate(&mut self, down: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.edit_all(window, cx, |text, selections| {
            edit::duplicate_lines(text, selections, down)
        });
    }

    fn select_all_occurrences(
        &mut self,
        _: &SelectAllOccurrences,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((text, held)) = self.held_or_word(cx) else {
            return;
        };
        let whole = self.selection(cx).is_empty() || self.in_word_run(cx);
        let others = edit::matches(&text, &text[held.clone()], whole)
            .filter(|found| found.start != held.start)
            .take(MOST_CARETS - 1);
        let every = std::iter::once(held.clone())
            .chain(others)
            .map(|range| (range, false))
            .collect();
        // One call: adding them one by one merges the whole set each time.
        self.state
            .update(cx, |state, cx| state.set_selections(every, cx));
    }

    fn in_word_run(&self, cx: &App) -> bool {
        self.word_run
            .as_ref()
            .is_some_and(|run| *run == self.state.read(cx).selections())
    }

    fn reveal(&mut self, cx: &mut Context<Self>) {
        if let Some(range) = self.walk.at().cloned() {
            self.set_selection(range, cx);
        }
        self.decorate(cx);
    }

    /// Decorates the matches near the view and near the current one alone: a short query has
    /// hundreds of thousands in a large file, too many to hand the library on each key.
    fn decorate(&mut self, cx: &mut Context<Self>) {
        let state = self.state.read(cx);
        let text = state.text();
        let near = |lines: Range<usize>| {
            lines.start.saturating_sub(FOUND_MARGIN)..lines.end.saturating_add(FOUND_MARGIN)
        };
        let shown = state.visible_row_range().map(near).unwrap_or_default();
        let mut aim = self.walk.at().map_or_else(Range::default, |at| {
            let line = text.offset_to_position(at.start.min(text.len())).line as usize;
            near(line..line + 1)
        });
        // Overlapping windows would list a match twice.
        if aim.start < shown.end && shown.start < aim.end {
            aim = aim.start.min(shown.start)..aim.end.max(shown.end);
            self.decorated = [aim, Range::default()];
        } else {
            self.decorated = [shown, aim];
        }
        let offset = |line: usize| {
            if line < text.lines_len() {
                text.line_start_offset(line)
            } else {
                text.len()
            }
        };
        let mut decorations = Vec::new();
        for lines in &self.decorated {
            if lines.is_empty() {
                continue;
            }
            let (from, to) = (offset(lines.start), offset(lines.end));
            let matches = &self.walk.matches;
            let first = matches.partition_point(|m| m.end <= from);
            for (at, range) in matches.iter().enumerate().skip(first) {
                if range.start >= to {
                    break;
                }
                let fill = if at == self.walk.current {
                    colours::SEARCH_MATCH_CURRENT.hsla()
                } else {
                    search_match()
                };
                decorations.push(
                    RangeDecoration::new(range.clone())
                        .with_style(RangeDecorationStyle::Fill)
                        .with_color(fill),
                );
            }
        }
        self.found.set(decorations, cx);
        cx.notify();
    }

    /// Decorates again once the text is laid out on lines outside the decorated ones.
    fn found_layer(&self, editor: WeakEntity<Self>) -> impl IntoElement {
        let state = self.state.clone();
        let decorated = self.decorated.clone();
        canvas(
            |_, _, _| {},
            move |_, (), _, cx| {
                let Some(shown) = state.read(cx).visible_row_range() else {
                    return;
                };
                let covered =
                    |lines: &Range<usize>| lines.start <= shown.start && shown.end <= lines.end;
                if !decorated.iter().any(covered) {
                    cx.defer(move |cx| {
                        editor.update(cx, Self::decorate).ok();
                    });
                }
            },
        )
        .absolute()
        .size_full()
    }

    pub fn set_language(&mut self, language: EditorLanguage, cx: &mut Context<Self>) {
        if language == self.options.language {
            return;
        }
        self.options.language = language;
        self.state.update(cx, |state, cx| {
            state.set_highlighter(language.highlighter().name(), cx);
            state.set_highlighter_factory(factory(language), cx);
        });
        cx.notify();
    }

    pub fn set_readonly(&mut self, readonly: bool, cx: &mut Context<Self>) {
        if readonly != self.options.readonly {
            self.options.readonly = readonly;
            cx.notify();
        }
    }

    /// Muted text an empty document shows.
    pub fn set_placeholder(
        &mut self,
        placeholder: impl Into<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let placeholder = placeholder.into();
        self.state.update(cx, |state, cx| {
            state.set_placeholder(placeholder, window, cx);
        });
    }

    /// Text shown muted after the caret's line, such as who last changed it.
    pub fn set_blame(&mut self, blame: Option<SharedString>, cx: &mut Context<Self>) {
        self.blame = blame;
        cx.notify();
    }

    pub fn set_blame_hint(&mut self, hint: Option<SharedString>, cx: &mut Context<Self>) {
        self.blame_hint = hint;
        cx.notify();
    }

    /// The hover card of the blame, over where it was painted.
    fn blame_tip(&self) -> Option<impl IntoElement + use<>> {
        let (at, hint) = (self.blame_at.get()?, self.blame_hint.clone()?);
        Some(mark(
            "editor-blame-hit",
            div()
                .id("editor-blame-hit")
                .absolute()
                .left(at.origin.x)
                .top(at.origin.y)
                .w(at.size.width)
                .h(at.size.height)
                .delayed_tooltip(tooltip_of(tooltip_card(hint))),
        ))
    }

    /// Paints the blame after the text is laid out, so it follows the caret and the scroll.
    fn blame_layer(&self, blame: SharedString, cx: &Context<Self>) -> impl IntoElement {
        let face = self.face();
        let state = self.state.clone();
        let (held, editor) = (self.blame_at.clone(), cx.entity_id());
        canvas(
            |_, _, _| {},
            move |area: Bounds<Pixels>, (), window, cx| {
                let state = state.read(cx);
                let text = state.text();
                let row = text.offset_to_position(state.cursor()).line as usize;
                let end = text.line_end_offset(row);
                let line = state
                    .range_to_bounds(&(end..end))
                    .filter(|line| area.contains(&line.origin));
                let Some(line) = line else {
                    // No hover box stays where the blame no longer shows.
                    if held.take().is_some() {
                        cx.defer(move |cx| cx.notify(editor));
                    }
                    return;
                };
                // The code face and ink: Monaco's token colour wins over the web's subtle class.
                let size = cx.theme().mono_font_size;
                let run = TextRun {
                    len: blame.len(),
                    font: gpui::font(face.clone()).italic(),
                    color: colours::FG.hsla(),
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                };
                let shaped = window
                    .text_system()
                    .shape_line(blame.clone(), size, &[run], None);
                let origin = point(line.origin.x + BLAME_GAP, line.origin.y);
                let at = Bounds::new(
                    origin - area.origin,
                    size_of(shaped.width, line.size.height),
                );
                if held.replace(Some(at)) != Some(at) {
                    cx.defer(move |cx| cx.notify(editor));
                }
                // A font that cannot paint leaves the line without its blame.
                shaped
                    .paint(origin, line.size.height, TextAlign::Left, None, window, cx)
                    .ok();
            },
        )
        // Without insets an absolute box starts after the text, outside the editor.
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }

    /// One unseen box per visible line with its text, for specs: the library paints the lines
    /// itself and records none. Each carries the colours the highlighter gives that line alone,
    /// which is what a spec can read of them. A release build draws none.
    fn line_probe(&self) -> impl IntoElement {
        let face = self.face();
        let state = self.state.clone();
        let (matches, current) = (self.walk.matches.clone(), self.walk.current);
        let problems = self.problems.clone();
        let language = self.options.language;
        let numbered = self.line_numbers;
        let probed = self.probed.clone();
        canvas(
            move |area: Bounds<Pixels>, window, cx| {
                let font = face.clone();
                let size = cx.theme().mono_font_size;
                let text = state.read(cx).text().clone();
                let mut shown = Vec::new();
                // The library sizes its gutter by shaping each digit alone, and checks the font
                // is monospace by setting each printable character between a W and an i.
                kira_ui::mark::painted("0123456789");
                let pitch: String = (' '..='~').flat_map(|c| [c, 'W', c, 'i']).collect();
                kira_ui::mark::painted(&pitch);
                let lines = text.lines_len();
                let rows = state.read(cx).visible_row_range().unwrap_or_default();
                let rows = rows.start.min(lines)..rows.end.min(lines);
                let offset = |row| match row < lines {
                    true => text.line_start_offset(row),
                    false => text.len(),
                };
                let visible = offset(rows.start)..offset(rows.end);
                let mut slot = probed.borrow_mut();
                let parsed = Probed::current(&mut slot, language, &text);
                // The painted lines take their colours from the whole document's parse.
                let theme = cx.theme().highlight_theme.clone();
                let all = match language {
                    EditorLanguage::Redis => highlight::redis_styles(&text.to_string(), &*theme),
                    _ => monaco::lay(parsed.highlighter.styles(&visible, &*theme), &parsed.marks),
                };
                for row in rows {
                    let start = text.line_start_offset(row);
                    let line = text.slice_line(row).to_string();
                    let Some(at) = state.read(cx).range_to_bounds(&(start..start)) else {
                        continue;
                    };
                    let colours = line_runs(&all, start, line.len());
                    let line = unpainted(div())
                        .font_family(font.clone())
                        .text_size(size)
                        .whitespace_nowrap()
                        .h(at.size.height)
                        .text_color(kira_ui::mark::unseen())
                        .child(
                            kira_ui::mark::text(line)
                                .highlights(colours)
                                .mark_highlights("editor-token"),
                        );
                    shown.push((at.origin, mark("editor-line", line).into_any_element()));
                    // The gutter's number, which the library paints and records nowhere. It ends
                    // `GUTTER_GAP` short of the text.
                    let width = (at.origin.x - area.origin.x - GUTTER_GAP).max(px(0.));
                    let number = unpainted(div())
                        .flex()
                        .justify_end()
                        .font_family(font.clone())
                        .text_size(size)
                        .w(width)
                        .h(at.size.height)
                        .text_color(kira_ui::mark::unseen())
                        .child(kira_ui::mark::text((row + 1).to_string()));
                    if numbered {
                        shown.push((
                            point(area.origin.x, at.origin.y),
                            mark("editor-line-numbers", number).into_any_element(),
                        ));
                    }
                }
                for (at, range) in matches.iter().enumerate() {
                    let Some(found) = state.read(cx).range_to_bounds(range) else {
                        continue;
                    };
                    let area = || div().w(found.size.width).h(found.size.height);
                    let inner = (at == current).then(|| mark("editor-find-current", area()));
                    let found_mark = mark("editor-find-match", area().children(inner));
                    shown.push((found.origin, found_mark.into_any_element()));
                }
                for (range, severity) in &problems {
                    let Some(found) = state.read(cx).range_to_bounds(range) else {
                        continue;
                    };
                    let id = match severity {
                        Severity::Error => "editor-squiggly-error",
                        Severity::Warning => "editor-squiggly-warning",
                    };
                    let area = div().w(found.size.width).h(found.size.height);
                    shown.push((found.origin, mark(id, area).into_any_element()));
                }
                for (origin, line) in &mut shown {
                    line.prepaint_as_root(*origin, AvailableSpace::min_size(), window, cx);
                }
                shown
            },
            |_, shown, window, cx| {
                for (_, mut line) in shown {
                    line.paint(window, cx);
                }
            },
        )
        .absolute()
        .size_full()
    }

    pub fn set_completions(&mut self, source: Rc<dyn CompletionSource>, cx: &mut Context<Self>) {
        self.state.update(cx, |state, _| {
            let lsp = state.lsp_mut();
            lsp.completion_provider = Some(Rc::new(Completer(source)));
            // The default paints the first n letters of a row, whether they match or not.
            lsp.set_completion_highlighter(Rc::new(highlight_characters));
        });
    }

    pub fn set_hover(&mut self, source: Rc<dyn HoverSource>, cx: &mut Context<Self>) {
        self.state.update(cx, |state, _| {
            state.lsp_mut().hover_provider = Some(Rc::new(Hoverer(source)));
        });
    }

    /// The repository's file viewer: the caret's line is filled and blocks fold.
    pub fn set_file_viewer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.file_viewer = true;
        self.state
            .update(cx, |state, cx| state.set_folding(true, window, cx));
        cx.notify();
    }

    pub fn hide_line_numbers(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.line_numbers = false;
        self.state.update(cx, |state, cx| {
            state.set_line_number(false, window, cx);
            state.set_indent_guides(false, window, cx);
        });
        cx.notify();
    }

    pub fn set_tints(&mut self, tints: Tints, cx: &mut Context<Self>) {
        self.tints = Some(tints);
        cx.notify();
    }

    /// Lints now with `source`, then after each pause in typing.
    pub fn set_diagnostics(&mut self, source: Rc<dyn Diagnostics>, cx: &mut Context<Self>) {
        self.diagnostics = Some(source);
        self.lint.cancel();
        self.diagnose(cx);
    }

    fn diagnose(&mut self, cx: &mut Context<Self>) {
        let Some(source) = self.diagnostics.clone() else {
            return;
        };
        let text = self.text(cx);
        let found = source.diagnose(&text);
        self.problems = found
            .iter()
            .flat_map(|d| {
                // The library underlines, and marks its card, per line.
                kira_ui::mark::painted(&d.message);
                per_line(&text, d.range.clone()).map(|line| (line, d.severity))
            })
            .collect();
        cx.notify();
        self.state.update(cx, |state, cx| {
            let found: Vec<_> = found
                .into_iter()
                .map(|d| {
                    let text = state.text();
                    let range = text.offset_to_position(d.range.start)
                        ..text.offset_to_position(d.range.end);
                    let severity = match d.severity {
                        Severity::Error => DiagnosticSeverity::Error,
                        Severity::Warning => DiagnosticSeverity::Warning,
                    };
                    Diagnostic::new(range, d.message).with_severity(severity)
                })
                .collect();
            if let Some(set) = state.diagnostics_mut() {
                set.clear();
                set.extend(found);
                cx.notify();
            }
        });
    }

    pub fn text(&self, cx: &App) -> SharedString {
        self.state.read(cx).value()
    }

    /// The text as of its last change, without the copy `text` makes.
    pub fn document(&self) -> &SharedString {
        &self.text
    }

    /// The line byte `offset` is on, counted from 0.
    pub fn line_of(&self, offset: usize, cx: &App) -> usize {
        let text = self.state.read(cx).text();
        text.offset_to_point(offset.min(text.len())).row
    }

    /// Writes a text from outside as one undo step; the same text changes nothing.
    pub fn set_text(
        &mut self,
        text: impl Into<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let text = text.into();
        if text == self.text(cx) {
            return;
        }
        self.synced = Some(text.clone());
        // A text that arrives in an empty editor sets its indentation, as a new model does.
        let indent = self
            .text
            .is_empty()
            .then(|| tab_size(&text, self.options.fixed_font));
        self.state.update(cx, |state, cx| {
            if let Some(indent) = indent {
                state.set_tab_size(indent, cx);
            }
            state.replace_all(text, window, cx);
        });
    }

    /// Inserts at the caret, with a space before it unless one or "(" already is.
    pub fn insert_text(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.state.update(cx, |state, cx| {
            let before = state.value()[..state.cursor()].chars().next_back();
            let spaced = match before {
                Some(c) if !c.is_whitespace() && c != '(' => format!(" {text}"),
                _ => text.to_owned(),
            };
            state.replace(spaced, window, cx);
        });
        self.focus(window, cx);
    }

    pub fn cursor(&self, cx: &App) -> usize {
        self.state.read(cx).cursor()
    }

    /// Where the caret was last painted, in window coordinates.
    pub fn caret_bounds(&self, cx: &App) -> Option<Bounds<Pixels>> {
        let state = self.state.read(cx);
        let at = state.cursor();
        state.range_to_bounds(&(at..at))
    }

    /// The selection, empty at the caret.
    pub fn selection(&self, cx: &App) -> Range<usize> {
        self.state.read(cx).selected_range()
    }

    pub fn set_selection(&mut self, range: Range<usize>, cx: &mut Context<Self>) {
        self.state
            .update(cx, |state, cx| state.set_selected_range(range, cx));
    }

    pub fn scroll_top(&self, cx: &App) -> Pixels {
        -self.state.read(cx).scroll_offset().y
    }

    pub fn set_scroll_top(&mut self, top: Pixels, cx: &mut Context<Self>) {
        self.state.update(cx, |state, cx| {
            let x = state.scroll_offset().x;
            state.set_scroll_offset(point(x, -top.max(px(0.))), cx);
        });
    }

    /// Whether the editor's own find bar is open: it takes Escape.
    pub fn is_find_open(&self) -> bool {
        self.panel.is_some()
    }

    pub fn focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.state.update(cx, |state, cx| state.focus(window, cx));
    }

    fn open_find(&mut self, _: &Find, window: &mut Window, cx: &mut Context<Self>) {
        self.open_search(window, cx);
    }

    /// Opens the find bar, or focuses it; also for a host that answers the app's Find.
    pub fn open_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let selection = self.selection(cx);
        let selected = self.text(cx)[selection].to_owned();
        open_panel(self, &selected, false, window, cx);
    }

    fn close_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.panel = None;
        self.closed(window, cx);
    }

    /// Escape in the document closes an open find bar.
    fn escape(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.key == "escape" && self.panel.is_some() {
            cx.stop_propagation();
            self.close_find(window, cx);
        }
    }

    fn comment_token(&self) -> Option<&'static str> {
        match self.options.language {
            EditorLanguage::Sql => Some("--"),
            EditorLanguage::Json | EditorLanguage::JavaScript | EditorLanguage::Mongo => Some("//"),
            EditorLanguage::Yaml => Some("#"),
            EditorLanguage::Xml
            | EditorLanguage::Text
            | EditorLanguage::Markdown
            | EditorLanguage::Redis => None,
        }
    }

    /// Applies a key's edit to the active selection as one undo step.
    fn edit(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        make: impl FnOnce(&str, Range<usize>) -> Option<Edit>,
    ) {
        self.edit_all(window, cx, |text, selections| {
            let edit = make(text, selections.first()?.clone())?;
            Some(LineEdit {
                range: edit.range,
                text: edit.text,
                selections: vec![edit.select],
            })
        });
    }

    /// Applies a key's edit over every selection, the active one first, as one undo step.
    fn edit_all(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        make: impl FnOnce(&str, &[Range<usize>]) -> Option<LineEdit>,
    ) {
        if self.options.readonly {
            return;
        }
        self.state.update(cx, |state, cx| {
            let held: Vec<_> = state.selections().into_iter().map(|(r, _)| r).collect();
            let Some(edit) = make(&state.value(), &held) else {
                return;
            };
            state.begin_undo_group();
            state.set_selected_range(edit.range, cx);
            state.replace(edit.text, window, cx);
            let left = edit.selections.into_iter().map(|r| (r, false)).collect();
            state.set_selections(left, cx);
            state.end_undo_group();
        });
    }

    fn toggle_comment(&mut self, _: &ToggleComment, window: &mut Window, cx: &mut Context<Self>) {
        let Some(token) = self.comment_token() else {
            return;
        };
        self.edit(window, cx, |text, selection| {
            edit::toggle_comment(text, selection, token)
        });
    }

    fn move_up(&mut self, _: &MoveLineUp, window: &mut Window, cx: &mut Context<Self>) {
        self.edit(window, cx, |text, selection| {
            edit::move_lines(text, selection, true)
        });
    }

    fn move_down(&mut self, _: &MoveLineDown, window: &mut Window, cx: &mut Context<Self>) {
        self.edit(window, cx, |text, selection| {
            edit::move_lines(text, selection, false)
        });
    }

    /// Tab accepts from an open menu: the library routes only Enter, Escape and the arrows to it.
    fn accept_completion(&mut self, _: &IndentInline, window: &mut Window, cx: &mut Context<Self>) {
        let enter = Enter {
            secondary: false,
            shift: false,
        };
        let accepted = self.state.update(cx, |state, cx| {
            state.completion_menu_state().open
                && state.route_overlay_action(Box::new(enter), window, cx)
        });
        if accepted {
            cx.stop_propagation();
        }
    }

    /// Enter is a newline with the list open: the list closes first, as only Tab accepts.
    fn close_completion(&mut self, _: &Enter, window: &mut Window, cx: &mut Context<Self>) {
        self.state.update(cx, |state, cx| {
            if state.completion_menu_state().open {
                state.route_overlay_action(Box::new(Escape), window, cx);
            }
        });
    }

    /// Selects the word at the caret, then each next occurrence of the selection.
    fn add_next(&mut self, _: &AddNextOccurrence, _: &mut Window, cx: &mut Context<Self>) {
        let bare = self.selection(cx).is_empty();
        let whole = bare || self.in_word_run(cx);
        let left = self.state.update(cx, |state, cx| {
            let text = state.value();
            let active = state.selected_range();
            if bare {
                if let Some(word) = edit::word_at(&text, active.start) {
                    state.set_selected_range(word, cx);
                }
            } else {
                let selected: Vec<_> = state.selections().into_iter().map(|(r, _)| r).collect();
                if let Some(next) = edit::next_occurrence(&text, &active, &selected, whole) {
                    state.add_selection(next, cx);
                }
            }
            state.selections()
        });
        self.word_run = whole.then_some(left);
    }

    /// A bracket or quote typed over a selection wraps it, except over the whole document.
    fn wrap_selection(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let keys = &event.keystroke;
        if keys.modifiers.control
            || keys.modifiers.platform
            || self.options.readonly
            // The web's repository editor surrounds nothing.
            || self.file_viewer
        {
            return;
        }
        let Some((open, close)) = keys
            .key_char
            .as_deref()
            .and_then(|open| Some((open.to_owned(), kira_ui::forms::closing(open)?)))
        else {
            return;
        };
        if !self.state.focus_handle(cx).is_focused(window) {
            return;
        }
        let selection = self.selection(cx);
        let whole = selection.len() == self.text(cx).len();
        if selection.is_empty() || whole {
            return;
        }
        cx.stop_propagation();
        self.edit(window, cx, |text, range| {
            let inner = &text[range.clone()];
            Some(Edit {
                text: format!("{open}{inner}{close}"),
                select: range.start + open.len()..range.end + open.len(),
                range,
            })
        });
    }
}

impl Render for Editor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let wrap = self.options.wrap.on();
        if wrap != self.wrapped {
            self.wrapped = wrap;
            self.state
                .update(cx, |state, cx| state.set_soft_wrap(wrap, window, cx));
        }
        let input = gpui_component::input::Editor::new(&self.state)
            .readonly(self.options.readonly)
            .active_line(self.file_viewer)
            .gutter_style(match self.line_numbers {
                true => gutter(self.face(), window, cx),
                false => GutterStyle::default().with_gap(px(0.)),
            })
            .h(gpui::relative(1.))
            .appearance(!self.options.flush)
            .bordered(!self.options.flush)
            .font_family(self.face());
        // A fitted editor has no numbers and a frame of its own: the smallest size pads least.
        let input = match self.line_numbers {
            true => input,
            false => input.with_size(Size::XSmall),
        };
        let probe = kira_ui::mark::RECORDING.then(|| self.line_probe());
        let tints = self
            .tints
            .as_ref()
            .map(|of| of(&self.text))
            .filter(|found| !found.is_empty())
            .map(|found| tint_layer(self.state.clone(), found));
        let found = (!self.walk.matches.is_empty()).then(|| self.found_layer(cx.weak_entity()));
        let lines = mark(
            "editor-lines",
            div()
                .size_full()
                .relative()
                .overflow_hidden()
                // The web's file editor has no padding over its first line.
                .child(match self.file_viewer {
                    true => div()
                        .absolute()
                        .inset_0()
                        .top(px(-VIEWER_INSET))
                        .child(input)
                        .into_any_element(),
                    false => input.into_any_element(),
                })
                .children(found)
                .children(tints)
                .children(probe),
        );
        // The web's read-only input element, for a spec.
        let native = (self.options.readonly && kira_ui::mark::RECORDING).then(|| {
            let cover = div().absolute().top_0().left_0().size_full();
            mark("editor-native-input", cover).data("readonly", "true")
        });
        let tip = self.blame.as_ref().and_then(|_| self.blame_tip());
        let blame = self.blame.clone().map(|blame| self.blame_layer(blame, cx));
        let editor = mark(
            "editor",
            div()
                .size_full()
                .relative()
                .child(lines)
                .children(blame)
                .children(tip)
                .children(native),
        )
        .focus(&self.state.focus_handle(cx))
        .role(Role::MultilineTextInput, self.options.label.clone());
        // The editing keys sit on the document alone, so none edits it from the find input.
        let document = div()
            .flex_1()
            .min_h_0()
            .key_context(CONTEXT)
            .on_action(cx.listener(Self::toggle_comment))
            .on_action(cx.listener(Self::move_up))
            .on_action(cx.listener(Self::move_down))
            .on_action(cx.listener(Self::add_next))
            .capture_action(cx.listener(Self::accept_completion))
            .capture_action(cx.listener(Self::close_completion))
            .capture_action(cx.listener(Self::copy_line))
            .capture_action(cx.listener(Self::cut_line))
            .capture_action(cx.listener(Self::paste_line))
            .on_action(cx.listener(Self::delete_line))
            .on_action(cx.listener(Self::copy_up))
            .on_action(cx.listener(Self::copy_down))
            .on_action(cx.listener(Self::select_all_occurrences))
            .capture_key_down(cx.listener(Self::wrap_selection))
            .capture_key_down(cx.listener(Self::escape))
            .child(editor);
        let host = div()
            .size_full()
            .flex()
            .flex_col()
            .on_action(cx.listener(Self::open_find))
            .on_action(cx.listener(Self::open_replace))
            .on_action(cx.listener(Self::find_next))
            .on_action(cx.listener(Self::find_previous))
            .children(self.panel.as_ref().map(|(panel, _)| panel.clone()))
            .child(document);
        let host = mark("editor-host", host)
            .data("language", self.options.language.id())
            .data("kira-editor-text", self.text.clone());
        // It scans the text up to the caret, and only specs read it.
        let host = match kira_ui::mark::RECORDING {
            true => host.data("kira-cursor", line_column(&self.text, self.cursor(cx))),
            false => host,
        };
        match &self.blame {
            Some(blame) => host.data("blame", blame.clone()),
            None => host,
        }
    }
}

/// A text that shows no indent takes Monaco's 4 spaces, the web's `CodeTextEditor` (the one that
/// draws in Monaco's face) 2.
fn tab_size(text: &str, narrow: bool) -> TabSize {
    let fallback = if narrow { 2 } else { 4 };
    let (tab_size, hard_tabs) = edit::detect_indent(text).unwrap_or((fallback, false));
    TabSize {
        tab_size,
        hard_tabs,
    }
}

/// The caret as `line:column`, both from 1, for specs.
fn line_column(text: &str, offset: usize) -> String {
    let before = text.get(..offset).unwrap_or(text);
    let start = before.rfind('\n').map_or(0, |i| i + 1);
    let line = before.matches('\n').count() + 1;
    format!("{line}:{}", before[start..].chars().count() + 1)
}
