//! The cell editor under a grid: the selected cell's value in the format it reads as, staged back
//! through the host's edits.

use std::collections::HashMap;
use std::rc::Rc;

use gpui::prelude::*;
use gpui::{
    AnyElement, App, Axis, Context, Entity, EventEmitter, FocusHandle, Global, SharedString,
    Subscription, Window, div, px,
};
use gpui_component::input::{InputEvent, InputState};
use kira_core::clock::Clock;
use kira_core::layout::LayoutStore;
use kira_editor::{DiffView, Editor, EditorEvent, EditorLanguage, EditorOptions, FindQuery};
use kira_i18n::messages::catalog::studio;
use kira_studio::beautify::Mode;
use kira_studio::celleditor::{
    self as cells, CellFormat, DetectInput, Generator, Guess, Note, decode_to_text,
    encode_from_text,
};
use kira_studio::page::{ColumnDescriptor, TabularPage, TypeClass};
use kira_ui::mark;
use kira_ui::panel::{SplitPane, split_panes};

use crate::view::say;

mod date_picker;
mod timestamp;
mod view;

/// The height range of the dock.
const DOCK_MIN: f32 = 120.0;
const DOCK_MAX: f32 = 480.0;

/// The loaded page a cell was read from: indexes mean nothing on any other.
#[derive(Clone)]
pub(crate) struct PageStamp(Rc<TabularPage>);

impl PageStamp {
    pub(crate) fn is(&self, page: &Rc<TabularPage>) -> bool {
        Rc::ptr_eq(&self.0, page)
    }
}

impl PartialEq for PageStamp {
    fn eq(&self, other: &Self) -> bool {
        self.is(&other.0)
    }
}

/// The selected cell, as its grid publishes it.
#[derive(Clone, PartialEq)]
pub(crate) struct Selected {
    pub connection_id: String,
    pub path: String,
    pub page: PageStamp,
    /// Display position of the row, and the column's name and type.
    pub row: usize,
    pub column: usize,
    pub name: String,
    pub data_type: String,
    pub type_class: TypeClass,
    /// The shown value, `None` for NULL.
    pub value: Option<String>,
    /// The loaded value of a staged cell.
    pub original: Option<Option<String>>,
    pub truncated: bool,
    pub masked: bool,
    pub has_primary_key: bool,
    pub generated: bool,
    pub pending_delete: bool,
    pub stale: bool,
    pub connection_read_only: bool,
    /// The grid takes edits of this cell.
    pub writable: bool,
}

impl Selected {
    /// The cell as a read-only view publishes it: no edit facts.
    pub(crate) fn of(
        connection_id: &str,
        path: &str,
        page: &Rc<TabularPage>,
        (row, column): (usize, usize),
        described: &ColumnDescriptor,
        value: Option<String>,
    ) -> Self {
        Self {
            connection_id: connection_id.to_owned(),
            path: path.to_owned(),
            page: PageStamp(page.clone()),
            row,
            column,
            name: described.name.clone(),
            data_type: described.data_type.clone(),
            type_class: described.type_class,
            value,
            original: None,
            truncated: false,
            masked: false,
            has_primary_key: false,
            generated: false,
            pending_delete: false,
            stale: false,
            connection_read_only: false,
            writable: false,
        }
    }

    fn key(&self) -> (usize, usize) {
        (self.row, self.column)
    }

    fn text(&self) -> &str {
        self.value.as_deref().unwrap_or_default()
    }

    fn override_key(&self) -> (String, String, String) {
        (
            self.connection_id.clone(),
            self.path.clone(),
            self.name.clone(),
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ReadOnly {
    ConnectionLost,
    Masked,
    Connection,
    PendingDelete,
    Generated,
    Truncated,
    NoPrimaryKey,
}

impl ReadOnly {
    fn of(cell: &Selected) -> Option<Self> {
        [
            (cell.stale, Self::ConnectionLost),
            (cell.masked, Self::Masked),
            (cell.connection_read_only, Self::Connection),
            (cell.pending_delete, Self::PendingDelete),
            (cell.generated, Self::Generated),
            (cell.truncated, Self::Truncated),
            (!cell.has_primary_key, Self::NoPrimaryKey),
        ]
        .into_iter()
        .find_map(|(on, reason)| on.then_some(reason))
    }

    fn name(self) -> &'static str {
        match self {
            Self::ConnectionLost => "connection-lost",
            Self::Masked => "masked",
            Self::Connection => "connection-read-only",
            Self::PendingDelete => "pending-delete",
            Self::Generated => "generated-column",
            Self::Truncated => "value-truncated",
            Self::NoPrimaryKey => "no-primary-key",
        }
    }
}

/// What the host does for the panel.
pub(crate) enum PanelEvent {
    Stage {
        page: PageStamp,
        row: usize,
        column: usize,
        value: String,
    },
    Revert {
        page: PageStamp,
        row: usize,
        column: usize,
    },
    Close,
}

/// The formats a person picked, per connection, table and column.
#[derive(Default)]
struct Overrides(HashMap<(String, String, String), CellFormat>);

impl Global for Overrides {}

struct Buffer {
    doc: String,
    /// The last beautify output and its mode: the document is formatted while it equals it.
    formatted: Option<(Mode, String)>,
    failure: Option<SharedString>,
    /// Frozen while the format is pinned, so typing never changes it.
    detection: String,
}

/// What the panel reads from the document, worked out when it changes and not per draw.
#[derive(Default)]
struct Derived {
    guess: Option<Guess>,
    problem: Option<cells::FormatProblem>,
    description: Option<Note>,
    decodes: bool,
    /// Built while the diff is open.
    sides: Option<Rc<view::Sides>>,
}

/// The format's own check of the document, already run.
struct Lint(Vec<kira_editor::Diagnostic>);

impl kira_editor::Diagnostics for Lint {
    fn diagnose(&self, _: &str) -> Vec<kira_editor::Diagnostic> {
        self.0.clone()
    }
}

pub(crate) struct CellPanel {
    tab_id: String,
    /// A console result: shown, never edited.
    viewer: bool,
    cell: Option<Selected>,
    buffer: Buffer,
    derived: Derived,
    editor: Entity<Editor>,
    decoded: Entity<Editor>,
    /// The document the decoded pane shows the bytes of.
    decoded_for: Option<String>,
    diff: Option<(Rc<view::Sides>, Entity<DiffView>)>,
    diff_open: bool,
    find: Option<Entity<InputState>>,
    find_options: kira_ui::panel::FindOptions,
    time: timestamp::Time,
    /// Where the generator menu is open.
    generating: Option<gpui::Point<gpui::Pixels>>,
    body: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<PanelEvent> for CellPanel {}

fn editor(
    language: EditorLanguage,
    label: SharedString,
    window: &mut Window,
    cx: &mut App,
) -> Entity<Editor> {
    let options = EditorOptions {
        language,
        label,
        flush: true,
        soft_wrap: true,
        ..EditorOptions::default()
    };
    Editor::new(options, String::new(), window, cx)
}

fn language_of(format: CellFormat) -> EditorLanguage {
    match format {
        CellFormat::Json => EditorLanguage::Json,
        CellFormat::Sql => EditorLanguage::Sql,
        CellFormat::Xml => EditorLanguage::Xml,
        _ => EditorLanguage::Text,
    }
}

impl CellPanel {
    pub(crate) fn new(
        tab_id: String,
        viewer: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let main = editor(EditorLanguage::Text, SharedString::default(), window, cx);
        let label = say(studio::CELL_EDITOR_DECODED_LABEL, cx);
        let decoded = editor(EditorLanguage::Text, label, window, cx);
        let time = timestamp::Time::new(window, cx);
        let body = cx.focus_handle();
        let mut subscriptions = vec![
            cx.subscribe_in(&main, window, |panel, _, event, window, cx| {
                if matches!(event, EditorEvent::Changed) {
                    panel.typed(window, cx);
                }
            }),
            cx.subscribe_in(&decoded, window, |panel, _, event, window, cx| {
                if matches!(event, EditorEvent::Changed) {
                    panel.decoded_typed(window, cx);
                }
            }),
            cx.subscribe_in(&time.field, window, |panel, _, event, window, cx| {
                if matches!(event, InputEvent::Change) {
                    panel.time_typed(window, cx);
                }
            }),
            cx.subscribe_in(&time.clock[0], window, |panel, _, event, window, cx| {
                if matches!(event, InputEvent::Change) {
                    panel.clock_typed(0, window, cx);
                }
            }),
            cx.subscribe_in(&time.clock[1], window, |panel, _, event, window, cx| {
                if matches!(event, InputEvent::Change) {
                    panel.clock_typed(1, window, cx);
                }
            }),
            cx.subscribe_in(&time.clock[2], window, |panel, _, event, window, cx| {
                if matches!(event, InputEvent::Change) {
                    panel.clock_typed(2, window, cx);
                }
            }),
            // Leaving the editing area stages; each keystroke does not.
            cx.on_focus_out(&body, window, |panel, _, _, cx| {
                if panel.time.picker.is_none() {
                    panel.stage(cx);
                }
            }),
        ];
        // A format picked in any panel holds for this one too.
        subscriptions.push(cx.observe_global_in::<Overrides>(window, Self::reformat));
        Self {
            tab_id,
            viewer,
            cell: None,
            buffer: Buffer {
                doc: String::new(),
                formatted: None,
                failure: None,
                detection: String::new(),
            },
            derived: Derived::default(),
            editor: main,
            decoded,
            decoded_for: None,
            diff: None,
            diff_open: false,
            find: None,
            find_options: kira_ui::panel::FindOptions::default(),
            time,
            generating: None,
            body,
            _subscriptions: subscriptions,
        }
    }

    pub(crate) fn is_open(&self) -> bool {
        self.cell.is_some()
    }

    /// Takes what the grid has selected now. A different cell stages what was typed in the last.
    pub(crate) fn show(
        &mut self,
        cell: Option<Selected>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.cell == cell {
            return;
        }
        let at = |c: &Selected| (c.key(), c.page.clone());
        let moved = self.cell.as_ref().map(at) != cell.as_ref().map(at);
        if moved {
            self.stage(cx);
            self.diff_open = false;
            self.time.picker = None;
            self.generating = None;
        }
        let reseed =
            moved || self.cell.as_ref().map(|c| &c.value) != cell.as_ref().map(|c| &c.value);
        self.cell = cell;
        if reseed {
            self.seed(window, cx);
        }
        self.sync(window, cx);
        cx.notify();
    }

    fn seed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let doc = self.original().to_owned();
        self.buffer = Buffer {
            detection: doc.clone(),
            doc,
            formatted: None,
            failure: None,
        };
        self.decoded_for = None;
        self.time.stale();
        let doc = self.buffer.doc.clone();
        self.editor
            .update(cx, |editor, cx| editor.set_text(&doc, window, cx));
    }

    fn original(&self) -> &str {
        self.cell.as_ref().map_or("", Selected::text)
    }

    fn dirty(&self) -> bool {
        self.buffer.doc != self.original()
    }

    fn read_only(&self) -> Option<ReadOnly> {
        (!self.viewer)
            .then(|| self.cell.as_ref().and_then(ReadOnly::of))
            .flatten()
    }

    fn editable(&self) -> bool {
        !self.viewer && self.read_only().is_none() && self.cell.as_ref().is_some_and(|c| c.writable)
    }

    fn detect(&self) -> Option<Guess> {
        let cell = self.cell.as_ref()?;
        cells::detect(&DetectInput {
            text: &self.buffer.detection,
            type_class: cell.type_class,
            column: &cell.name,
        })
        .into_iter()
        .next()
    }

    fn picked(&self, cx: &App) -> Option<CellFormat> {
        let key = self.cell.as_ref()?.override_key();
        cx.try_global::<Overrides>()?.0.get(&key).copied()
    }

    fn format(&self, cx: &App) -> CellFormat {
        self.picked(cx)
            .or_else(|| self.derived.guess.as_ref().map(|g| g.format))
            .unwrap_or(CellFormat::Text)
    }

    fn pick(&mut self, format: Option<CellFormat>, cx: &mut Context<Self>) {
        let Some(key) = self.cell.as_ref().map(Selected::override_key) else {
            return;
        };
        let overrides = &mut cx.default_global::<Overrides>().0;
        match format {
            Some(format) => overrides.insert(key, format),
            None => overrides.remove(&key),
        };
    }

    fn reformat(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.buffer.detection.clone_from(&self.buffer.doc);
        self.decoded_for = None;
        self.time.stale();
        self.sync(window, cx);
        cx.notify();
    }

    /// Makes the panes match the document, the format and whether the cell takes edits.
    fn sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.derived.guess = self.detect();
        let format = self.format(cx);
        let readonly = !self.editable();
        let language = language_of(format);
        self.editor.update(cx, |editor, cx| {
            editor.set_language(language, cx);
            editor.set_readonly(readonly, cx);
        });
        self.derived.problem = self.problem(format);
        self.derived.description = cells::describe_value(format, &self.buffer.doc);
        self.derived.decodes = decode_to_text(format, &self.buffer.doc).is_some();
        self.derived.sides = self.diff_open.then(|| Rc::new(self.sides()));
        self.lint(cx);
        if format.is_encoded() && !format.is_timestamp() {
            self.sync_decoded(format, readonly, window, cx);
        }
        if format.is_timestamp() {
            self.sync_time(format, window, cx);
        }
    }

    fn lint(&mut self, cx: &mut Context<Self>) {
        let found = self.derived.problem.as_ref().map(|problem| {
            let doc = &self.buffer.doc;
            // One character at the error, the whole document when its place is unknown.
            let range = match problem.offset {
                Some(at) => {
                    let from = doc.floor_char_boundary(at);
                    from..doc.ceil_char_boundary(from + 1)
                }
                None => 0..doc.len(),
            };
            kira_editor::Diagnostic {
                range,
                message: view::note(&problem.note, cx),
                severity: kira_editor::Severity::Error,
            }
        });
        let source = Rc::new(Lint(found.into_iter().collect()));
        self.editor
            .update(cx, |editor, cx| editor.set_diagnostics(source, cx));
    }

    fn problem(&self, format: CellFormat) -> Option<cells::FormatProblem> {
        let cell = self.cell.as_ref()?;
        cell.value.as_ref()?;
        cells::validate(format, &self.buffer.doc, cell.truncated)
    }

    fn sync_decoded(
        &mut self,
        format: CellFormat,
        readonly: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.decoded
            .update(cx, |editor, cx| editor.set_readonly(readonly, cx));
        if self.decoded_for.as_ref() == Some(&self.buffer.doc) {
            return;
        }
        self.decoded_for = Some(self.buffer.doc.clone());
        if let Some(text) = decode_to_text(format, &self.buffer.doc) {
            let language = if serde_json::from_str::<serde_json::Value>(&text)
                .is_ok_and(|v| v.is_object() || v.is_array())
            {
                EditorLanguage::Json
            } else {
                EditorLanguage::Text
            };
            self.decoded.update(cx, |editor, cx| {
                editor.set_language(language, cx);
                editor.set_text(&text, window, cx);
            });
        }
    }

    fn typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.editor.read(cx).text(cx).to_string();
        if text != self.buffer.doc {
            self.write(text, window, cx);
        }
    }

    /// Takes a new document from any pane or action.
    fn write(&mut self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        self.buffer.doc = text;
        self.buffer.failure = None;
        if !self.format(cx).is_encoded() {
            self.buffer.detection.clone_from(&self.buffer.doc);
        }
        if self.editor.read(cx).text(cx) != self.buffer.doc {
            let doc = self.buffer.doc.clone();
            self.editor
                .update(cx, |editor, cx| editor.set_text(&doc, window, cx));
        }
        self.sync(window, cx);
        cx.notify();
    }

    fn decoded_typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let format = self.format(cx);
        let text = self.decoded.read(cx).text(cx).to_string();
        let shown = decode_to_text(format, &self.buffer.doc);
        if !self.editable() || shown.as_deref() == Some(text.as_str()) {
            return;
        }
        let doc = encode_from_text(format, &text, &self.buffer.doc);
        // The decoded pane is the source: it must not be rewritten from its own encoding.
        self.decoded_for = Some(doc.clone());
        self.write(doc, window, cx);
    }

    fn beautify(&mut self, mode: Mode, window: &mut Window, cx: &mut Context<Self>) {
        let format = self.format(cx);
        match cells::beautify_for(format, &self.buffer.doc, mode) {
            Some(Ok(text)) => {
                self.write(text.clone(), window, cx);
                self.buffer.formatted = Some((mode, text));
            }
            Some(Err(reason)) => {
                self.buffer.failure = Some(view::reason(&reason, cx));
                cx.notify();
            }
            None => {
                self.buffer.failure = Some(say(studio::BEAUTIFY_FAILED_ERROR, cx));
                cx.notify();
            }
        }
    }

    fn generate(&mut self, generator: Generator, window: &mut Window, cx: &mut Context<Self>) {
        if !self.editable() {
            return;
        }
        let now = Clock::now(cx).as_millisecond();
        let value = generator.run(self.format(cx), now);
        self.write(value, window, cx);
        self.time.stale();
        self.sync(window, cx);
        self.stage(cx);
    }

    /// Hands a typed change to the grid.
    fn stage(&mut self, cx: &mut Context<Self>) {
        if !self.editable() || !self.dirty() {
            return;
        }
        let Some(cell) = &self.cell else { return };
        cx.emit(PanelEvent::Stage {
            page: cell.page.clone(),
            row: cell.row,
            column: cell.column,
            value: self.buffer.doc.clone(),
        });
    }

    /// Drops what was typed and what was staged.
    fn revert(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(cell) = self.cell.as_ref() else {
            return;
        };
        let (page, row, column) = (cell.page.clone(), cell.row, cell.column);
        self.seed(window, cx);
        self.sync(window, cx);
        // Leaving the editor for the button may stage first: the host drops that too.
        if self.editable() {
            cx.emit(PanelEvent::Revert { page, row, column });
        }
        cx.notify();
    }

    fn toggle_diff(&mut self, cx: &mut Context<Self>) {
        self.diff_open = !self.diff_open;
        self.derived.sides = self.diff_open.then(|| Rc::new(self.sides()));
        if self.diff_open && self.find.take().is_some() {
            self.editor.update(cx, |editor, cx| editor.clear_find(cx));
        }
        cx.notify();
    }

    fn toggle_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.find.is_some() {
            self.close_find(window, cx);
            return;
        }
        self.diff_open = false;
        let input = cx.new(|cx| InputState::new(window, cx));
        cx.subscribe_in(&input, window, |panel, _, event, _, cx| {
            if matches!(event, InputEvent::Change) {
                panel.research(cx);
            }
        })
        .detach();
        input.update(cx, |input, cx| input.focus(window, cx));
        self.find = Some(input);
        cx.notify();
    }

    fn close_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.find.take().is_none() {
            return;
        }
        self.editor.update(cx, |editor, cx| editor.clear_find(cx));
        let handle = self.body.clone();
        window.focus(&handle, cx);
        cx.notify();
    }

    fn research(&mut self, cx: &mut Context<Self>) {
        let Some(input) = &self.find else { return };
        let query = FindQuery {
            text: input.read(cx).value().to_string(),
            match_case: self.find_options.match_case,
            whole_word: self.find_options.whole_word,
            regex: self.find_options.regex,
        };
        self.editor.update(cx, |editor, cx| editor.find(query, cx));
        cx.notify();
    }

    fn step(&mut self, forward: bool, cx: &mut Context<Self>) {
        self.editor
            .update(cx, |editor, cx| editor.find_step(forward, cx));
        cx.notify();
    }
}

/// `content` with the panel docked under it while a cell is selected.
pub(crate) fn dock(
    content: AnyElement,
    panel: &Entity<CellPanel>,
    layout: &Entity<LayoutStore>,
    cx: &App,
) -> AnyElement {
    let state = panel.read(cx);
    if !state.is_open() {
        return content;
    }
    let height = layout.read(cx).layout(cx).panel.cell_editor.height as f32;
    let docked = mark("cell-editor", div().size_full().child(panel.clone()))
        .data("tab-id", state.tab_id.clone());
    let store = layout.clone();
    let panes = vec![
        SplitPane::new(div().size_full().flex().flex_col().child(content)),
        SplitPane::new(docked)
            .size(height)
            .range(DOCK_MIN, DOCK_MAX)
            .fixed()
            .divider_label(say(studio::CELL_EDITOR_RESIZE_ARIA, cx)),
    ];
    let split =
        split_panes("cell-editor-split", Axis::Vertical, panes).on_resize(move |sizes, _, cx| {
            if let Some(&dock) = sizes.get(1) {
                let height = f64::from((dock + 0.01).floor());
                store.update(cx, |store, cx| store.set_cell_editor_height(height, cx));
            }
        });
    div()
        .flex_1()
        .min_h(px(0.0))
        .child(split)
        .into_any_element()
}
