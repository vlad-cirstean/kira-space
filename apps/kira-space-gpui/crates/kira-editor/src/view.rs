//! The editor view.

use std::ops::Range;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    App, AppContext as _, Context, Entity, EventEmitter, Focusable as _, Global,
    InteractiveElement as _, IntoElement, KeyBinding, KeyDownEvent, ParentElement as _, Pixels,
    Render, SharedString, Styled as _, Subscription, Window, actions, div, point, px,
};
use gpui_component::highlighter::{Diagnostic, DiagnosticSeverity};
use gpui_component::input::{EditorState, InputEvent, Redo, RopeExt as _};
use kira_ui::mark::mark;
use kira_ui::timer::Debounce;

use crate::edit::{self, Edit};
use crate::lsp::{Completer, Hoverer};
use crate::{CompletionSource, Diagnostics, EditorLanguage, HoverSource, Severity};

/// How long typing rests before the document is linted again.
const LINT_DELAY: Duration = Duration::from_millis(250);

actions!(
    kira_editor,
    [ToggleComment, MoveLineUp, MoveLineDown, AddNextOccurrence]
);

/// The key context of the wrapper around the library's "Input".
const CONTEXT: &str = "KiraEditor";

struct Keys;

impl Global for Keys {}

/// Binds the keys once, at the first editor.
fn bind_keys(cx: &mut App) {
    if cx.has_global::<Keys>() {
        return;
    }
    cx.set_global(Keys);
    let context = Some("KiraEditor > Input");
    cx.bind_keys([
        KeyBinding::new("secondary-/", ToggleComment, context),
        KeyBinding::new("alt-up", MoveLineUp, context),
        KeyBinding::new("alt-down", MoveLineDown, context),
        KeyBinding::new("secondary-d", AddNextOccurrence, context),
        KeyBinding::new("secondary-shift-z", Redo, context),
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
        bind_keys(cx);
        let (language, wrap, text) = (options.language, options.soft_wrap, text.into());
        let shown = text.clone();
        let state = cx.new(|cx| {
            EditorState::new(window, cx)
                .language(language.highlighter().name())
                .soft_wrap(wrap)
                .default_value(text)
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
                cx.notify();
            }
            InputEvent::Focus => cx.emit(EditorEvent::Focus),
            InputEvent::Blur => cx.emit(EditorEvent::Blur),
            InputEvent::PressEnter { .. } => {}
        }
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
        let lines = mark("editor-lines", div().size_full().child(input));
        let editor = mark("editor", div().size_full().child(lines));
        let host = div()
            .size_full()
            .key_context(CONTEXT)
            .on_action(cx.listener(Self::toggle_comment))
            .on_action(cx.listener(Self::move_up))
            .on_action(cx.listener(Self::move_down))
            .on_action(cx.listener(Self::add_next))
            .capture_key_down(cx.listener(Self::wrap_selection))
            .child(editor);
        mark("editor-host", host)
            .data("language", self.options.language.id())
            .data("kira-editor-text", self.text.clone())
    }
}
