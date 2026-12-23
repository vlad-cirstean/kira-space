//! The editor view.

use std::ops::Range;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, App, AppContext as _, AvailableSpace, Bounds, Context, Entity, EventEmitter,
    Focusable as _, Global, InteractiveElement as _, IntoElement, KeyBinding, KeyDownEvent,
    ParentElement as _, Pixels, Render, SharedString, Styled as _, Subscription, TextAlign,
    TextRun, Window, actions, canvas, div, point, px,
};
use gpui_component::ActiveTheme as _;
use gpui_component::highlighter::{Diagnostic, DiagnosticSeverity};
use gpui_component::input::{
    EditorState, InputEvent, PopoverPart, RangeDecoration, RangeDecorationCollection,
    RangeDecorationStyle, Redo, RopeExt as _, set_popover_decorator,
};
use kira_ui::mark::mark;
use kira_ui::timer::Debounce;
use kira_ui::tokens::colours;

use crate::edit::{self, Edit};
use crate::find::{FindQuery, Walk};
use crate::find_panel::{self, FindPanel, PanelEvent};
use crate::highlight;
use crate::lsp::{Completer, Hoverer};
use crate::{CompletionSource, Diagnostics, EditorLanguage, HoverSource, Severity};

/// How long typing rests before the document is linted again.
const LINT_DELAY: Duration = Duration::from_millis(250);

actions!(
    kira_editor,
    [
        ToggleComment,
        MoveLineUp,
        MoveLineDown,
        AddNextOccurrence,
        Find
    ]
);

/// The key context of the wrapper around the library's "Input".
const CONTEXT: &str = "KiraEditor";

struct Keys;

impl Global for Keys {}

/// Space between a line's end and its blame.
const BLAME_GAP: Pixels = px(24.);

/// Find, comment, next occurrence and redo under the platform's main modifier. `KeyBinding::new`
/// reads no `secondary-`.
const MAIN_KEYS: [&str; 4] = if cfg!(target_os = "macos") {
    ["cmd-f", "cmd-/", "cmd-d", "cmd-shift-z"]
} else {
    ["ctrl-f", "ctrl-/", "ctrl-d", "ctrl-shift-z"]
};

/// The marks of the library's completion menu and hover card.
fn mark_popover(part: PopoverPart, element: AnyElement) -> AnyElement {
    match part {
        PopoverPart::CompletionMenu => mark("suggest-widget", element).into_any_element(),
        PopoverPart::CompletionRow { selected, .. } => mark("editor-list-row", element)
            .selected(selected)
            .into_any_element(),
        PopoverPart::Hover { .. } => mark("editor-hover", element).into_any_element(),
    }
}

/// Binds the keys and registers the grammar once, at the first editor.
pub(crate) fn init(cx: &mut App) {
    if cx.has_global::<Keys>() {
        return;
    }
    cx.set_global(Keys);
    highlight::register_sql();
    set_popover_decorator(cx, Rc::new(mark_popover));
    let context = Some("KiraEditor > Input");
    let [find, comment, next, redo] = MAIN_KEYS;
    cx.bind_keys([
        KeyBinding::new(find, Find, context),
        KeyBinding::new(find, Find, Some(find_panel::CONTEXT)),
        KeyBinding::new(find, Find, Some(crate::diff::CONTEXT)),
        KeyBinding::new(comment, ToggleComment, context),
        KeyBinding::new("alt-up", MoveLineUp, context),
        KeyBinding::new("alt-down", MoveLineDown, context),
        KeyBinding::new(next, AddNextOccurrence, context),
        KeyBinding::new(redo, Redo, context),
    ]);
}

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditorEvent {
    /// The user changed the text. A `set_text` does not count.
    Changed,
    /// The caret moved, to this offset.
    Cursor(usize),
    Focus,
    Blur,
}

/// One document in a code editor.
pub struct Editor {
    state: Entity<EditorState>,
    options: EditorOptions,
    /// The text of the last `set_text`, whose change event is not the user's.
    synced: Option<SharedString>,
    /// The document as of its last change, for the mark.
    text: SharedString,
    cursor: usize,
    diagnostics: Option<Rc<dyn Diagnostics>>,
    lint: Debounce<Self>,
    query: FindQuery,
    /// The find bar, while open.
    panel: Option<(Entity<FindPanel>, Subscription)>,
    walk: Walk,
    found: RangeDecorationCollection,
    blame: Option<SharedString>,
    _subscriptions: [Subscription; 2],
}

impl EventEmitter<EditorEvent> for Editor {}

impl Editor {
    pub fn new(
        options: EditorOptions,
        text: impl Into<SharedString>,
        window: &mut Window,
        cx: &mut App,
    ) -> Entity<Self> {
        init(cx);
        let (language, wrap, text) = (options.language, options.soft_wrap, text.into());
        let shown = text.clone();
        let state = cx.new(|cx| {
            // The library's own search matches literals only; `open_find` replaces it.
            EditorState::new(window, cx)
                .language(language.highlighter().name())
                .searchable(false)
                .soft_wrap(wrap)
                .default_value(text)
        });
        let found = state.update(cx, |state, cx| {
            if language == EditorLanguage::Redis {
                state.set_highlighter_factory(highlight::redis_factory(), cx);
            }
            state.create_range_decorations_collection(Vec::new(), cx)
        });
        cx.new(|cx| {
            let changes = cx.subscribe(&state, Self::on_input);
            let moves = cx.observe(&state, |this: &mut Self, state, cx| {
                let cursor = state.read(cx).cursor();
                if cursor != this.cursor {
                    this.cursor = cursor;
                    cx.emit(EditorEvent::Cursor(cursor));
                }
            });
            Self {
                state,
                options,
                synced: None,
                text: shown,
                cursor: 0,
                diagnostics: None,
                lint: Debounce::new(LINT_DELAY),
                query: FindQuery::default(),
                panel: None,
                walk: Walk::default(),
                found,
                blame: None,
                _subscriptions: [changes, moves],
            }
        })
    }

    fn on_input(&mut self, state: Entity<EditorState>, event: &InputEvent, cx: &mut Context<Self>) {
        match event {
            InputEvent::Change => {
                self.text = state.read(cx).value();
                if self.synced.take().as_ref() != Some(&self.text) {
                    cx.emit(EditorEvent::Changed);
                }
                // The library drops the set on every change.
                self.lint.call(cx, Self::diagnose);
                self.search(cx);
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

    /// Selects the next or previous match, wrapping.
    pub fn find_step(&mut self, forward: bool, cx: &mut Context<Self>) {
        self.walk.step(forward);
        self.reveal(cx);
    }

    /// The current match and the count, as "3/7".
    pub fn find_counter(&self) -> String {
        self.walk.counter()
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

    fn reveal(&mut self, cx: &mut Context<Self>) {
        if let Some(range) = self.walk.at().cloned() {
            self.set_selection(range, cx);
        }
        self.decorate(cx);
    }

    fn decorate(&mut self, cx: &mut Context<Self>) {
        let decorations = self
            .walk
            .matches
            .iter()
            .enumerate()
            .map(|(at, range)| {
                // The web mixes 25% for other matches; no token carries it, so they are framed.
                let style = if at == self.walk.current {
                    RangeDecorationStyle::Fill
                } else {
                    RangeDecorationStyle::Frame
                };
                RangeDecoration::new(range.clone())
                    .with_style(style)
                    .with_color(colours::SEARCH_MATCH_CURRENT.hsla())
            })
            .collect();
        self.found.set(decorations, cx);
        cx.notify();
    }

    /// Text shown muted after the caret's line, such as who last changed it.
    pub fn set_blame(&mut self, blame: Option<SharedString>, cx: &mut Context<Self>) {
        self.blame = blame;
        cx.notify();
    }

    /// Paints the blame after the text is laid out, so it follows the caret and the scroll.
    fn blame_layer(&self, blame: SharedString) -> impl IntoElement {
        let state = self.state.clone();
        canvas(
            |_, _, _| {},
            move |area: Bounds<Pixels>, (), window, cx| {
                let state = state.read(cx);
                let text = state.text();
                let row = text.offset_to_position(state.cursor()).line as usize;
                let end = text.line_end_offset(row);
                let Some(line) = state.range_to_bounds(&(end..end)) else {
                    return;
                };
                if !area.contains(&line.origin) {
                    return;
                }
                let style = window.text_style();
                let size = style.font_size.to_pixels(window.rem_size());
                let run = TextRun {
                    len: blame.len(),
                    font: style.font(),
                    color: colours::FG_MUTED.hsla(),
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                };
                let shaped = window
                    .text_system()
                    .shape_line(blame.clone(), size, &[run], None);
                let origin = point(line.origin.x + BLAME_GAP, line.origin.y);
                // A font that cannot paint leaves the line without its blame.
                shaped
                    .paint(origin, line.size.height, TextAlign::Left, None, window, cx)
                    .ok();
            },
        )
        .absolute()
        .size_full()
    }

    /// One unseen box per visible line with its text, for specs: the library paints the lines
    /// itself and records none. A release build draws none.
    fn line_probe(&self) -> impl IntoElement {
        let state = self.state.clone();
        let (matches, current) = (self.walk.matches.clone(), self.walk.current);
        canvas(
            move |_, window, cx| {
                let font = cx.theme().mono_font_family.clone();
                let size = cx.theme().mono_font_size;
                let state = state.read(cx);
                let text = state.text();
                let mut shown = Vec::new();
                for row in 0..text.lines_len() {
                    let start = text.line_start_offset(row);
                    let Some(at) = state.range_to_bounds(&(start..start)) else {
                        if shown.is_empty() {
                            continue;
                        }
                        break;
                    };
                    let line = text.slice_line(row).to_string();
                    let line = div()
                        .font_family(font.clone())
                        .text_size(size)
                        .whitespace_nowrap()
                        .h(at.size.height)
                        .text_color(kira_ui::mark::unseen())
                        .child(kira_ui::mark::text(line));
                    shown.push((at.origin, mark("editor-line", line).into_any_element()));
                }
                for (at, range) in matches.iter().enumerate() {
                    let Some(found) = state.range_to_bounds(range) else {
                        continue;
                    };
                    let area = || div().w(found.size.width).h(found.size.height);
                    let inner = (at == current).then(|| mark("editor-find-current", area()));
                    let found_mark = mark("editor-find-match", area().children(inner));
                    shown.push((found.origin, found_mark.into_any_element()));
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
            state.lsp_mut().completion_provider = Some(Rc::new(Completer(source)));
        });
    }

    pub fn set_hover(&mut self, source: Rc<dyn HoverSource>, cx: &mut Context<Self>) {
        self.state.update(cx, |state, _| {
            state.lsp_mut().hover_provider = Some(Rc::new(Hoverer(source)));
        });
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
        self.state.update(cx, |state, cx| {
            let found = source.diagnose(&state.value());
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
        self.state
            .update(cx, |state, cx| state.replace_all(text, window, cx));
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

    pub fn focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.state.update(cx, |state, cx| state.focus(window, cx));
    }

    /// Opens the find bar, or focuses it.
    fn open_find(&mut self, _: &Find, window: &mut Window, cx: &mut Context<Self>) {
        let selection = self.selection(cx);
        let selected = self.text(cx)[selection].to_owned();
        let panel = match &self.panel {
            Some((panel, _)) => panel.clone(),
            None => {
                let panel = cx.new(|cx| FindPanel::new(window, cx));
                let events = cx.subscribe_in(&panel, window, Self::on_panel);
                self.panel = Some((panel.clone(), events));
                panel
            }
        };
        panel.update(cx, |panel, cx| panel.open(&selected, window, cx));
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
                self.find(query, cx);
            }
            PanelEvent::Next => self.find_step(true, cx),
            PanelEvent::Previous => self.find_step(false, cx),
            PanelEvent::Close => return self.close_find(window, cx),
        }
        let counter = self.find_counter();
        panel.update(cx, |panel, cx| panel.set_counter(counter, cx));
    }

    fn close_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.panel = None;
        self.clear_find(cx);
        self.focus(window, cx);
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
            EditorLanguage::Text | EditorLanguage::Markdown | EditorLanguage::Redis => None,
        }
    }

    /// Applies a key's edit to the active selection as one undo step.
    fn edit(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        make: impl FnOnce(&str, Range<usize>) -> Option<Edit>,
    ) {
        if self.options.readonly {
            return;
        }
        self.state.update(cx, |state, cx| {
            let Some(edit) = make(&state.value(), state.selected_range()) else {
                return;
            };
            state.begin_undo_group();
            state.set_selected_range(edit.range, cx);
            state.replace(edit.text, window, cx);
            state.set_selected_range(edit.select, cx);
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

    /// Selects the word at the caret, then each next occurrence of the selection.
    fn add_next(&mut self, _: &AddNextOccurrence, _: &mut Window, cx: &mut Context<Self>) {
        self.state.update(cx, |state, cx| {
            let text = state.value();
            let active = state.selected_range();
            if active.is_empty() {
                if let Some(word) = edit::word_at(&text, active.start) {
                    state.set_selected_range(word, cx);
                }
                return;
            }
            let selected: Vec<_> = state.selections().into_iter().map(|(r, _)| r).collect();
            if let Some(next) = edit::next_occurrence(&text, &active, &selected) {
                state.add_selection(next, cx);
            }
        });
    }

    /// A bracket or quote typed over a selection wraps it, except over the whole document.
    fn wrap_selection(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let keys = &event.keystroke;
        if keys.modifiers.control || keys.modifiers.platform || self.options.readonly {
            return;
        }
        let Some((open, close)) = keys
            .key_char
            .as_deref()
            .and_then(|open| Some((open.to_owned(), edit::closing(open)?)))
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
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let input = gpui_component::input::Editor::new(&self.state)
            .readonly(self.options.readonly)
            .appearance(!self.options.flush)
            .bordered(!self.options.flush);
        let probe = kira_ui::mark::RECORDING.then(|| self.line_probe());
        let lines = mark(
            "editor-lines",
            div().size_full().relative().child(input).children(probe),
        );
        let blame = self.blame.clone().map(|blame| self.blame_layer(blame));
        let editor = mark(
            "editor",
            div().size_full().relative().child(lines).children(blame),
        );
        // The editing keys sit on the document alone, so none edits it from the find input.
        let document = div()
            .flex_1()
            .min_h_0()
            .key_context(CONTEXT)
            .on_action(cx.listener(Self::toggle_comment))
            .on_action(cx.listener(Self::move_up))
            .on_action(cx.listener(Self::move_down))
            .on_action(cx.listener(Self::add_next))
            .capture_key_down(cx.listener(Self::wrap_selection))
            .capture_key_down(cx.listener(Self::escape))
            .child(editor);
        let host = div()
            .size_full()
            .flex()
            .flex_col()
            .on_action(cx.listener(Self::open_find))
            .children(self.panel.as_ref().map(|(panel, _)| panel.clone()))
            .child(document);
        let host = mark("editor-host", host)
            .data("language", self.options.language.id())
            .data("kira-editor-text", self.text.clone());
        match &self.blame {
            Some(blame) => host.data("blame", blame.clone()),
            None => host,
        }
    }
}
