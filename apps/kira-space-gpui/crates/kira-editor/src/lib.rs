//! The code editor over gpui-component's input and highlighter. Offsets are UTF-8 byte offsets.

// Declared ahead of their first use: Cargo denies an unused dependency.
use anyhow as _;
use lsp_types as _;
use regex as _;
use similar as _;

pub mod config_pane;
mod deferred;
mod diff;
mod edit;
mod find;
mod find_panel;
mod fitted;
mod highlight;
mod lsp;
mod marks;
mod monaco;
mod service;
mod view;
#[cfg(test)]
mod window_tests;

use gpui::{App, Global, HighlightStyle};
use gpui_component::ActiveTheme as _;
use gpui_component::highlighter::{Language, SyntaxHighlighter};
use gpui_component::input::{Rope, RopeExt as _};
use std::collections::HashMap;
use std::ops::Range;
use tree_sitter::{InputEdit, Point};

pub use diff::{DiffCaret, DiffLineAction, DiffMarkIds, DiffMarks, DiffNote, DiffRow, DiffView};
pub use find::FindQuery;
pub use find_panel::{FindField, find_labels};
pub use fitted::FittedCode;
pub use marks::{ProblemMark, ProblemMarks};
pub use service::{
    Completion, CompletionKind, CompletionSource, Completions, Diagnostic, Diagnostics, Formatter,
    Hover, HoverSource, Severity,
};
pub use view::{
    AddNextOccurrence, Editor, EditorEvent, EditorOptions, Find, MoveLineDown, MoveLineUp, Tints,
    ToggleComment, Wrap,
};

/// One highlighter per grammar: building one compiles its queries, too slow to repeat per draw.
#[derive(Default)]
struct Highlighters(HashMap<&'static str, SyntaxHighlighter>);

impl Global for Highlighters {}

fn end_point(text: &Rope) -> Point {
    let row = text.lines_len().saturating_sub(1);
    Point::new(row, text.len() - text.line_start_offset(row))
}

/// Parses `text` in place of what `highlighter` held.
fn reparse(highlighter: &mut SyntaxHighlighter, text: &Rope) {
    // The old tree takes the change as one edit over the whole text.
    let edit = InputEdit {
        start_byte: 0,
        old_end_byte: highlighter.text().len(),
        new_end_byte: text.len(),
        start_position: Point::new(0, 0),
        old_end_position: end_point(highlighter.text()),
        new_end_position: end_point(text),
    };
    highlighter.update(Some(edit), text, None);
}

/// The languages a Kira editor highlights with a bundled grammar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EditorLanguage {
    #[default]
    Text,
    Sql,
    Json,
    /// Highlighted by the HTML grammar, which reads XML's tags, attributes and comments.
    Xml,
    JavaScript,
    Yaml,
    Markdown,
    /// The console's `db.<collection>.<method>()` statements.
    Mongo,
    /// The console's command lines.
    Redis,
}

impl EditorLanguage {
    /// The language of a command of a connection of `kind`; `sql` when the kind has a SQL dialect.
    pub fn of_connection(kind: &str, sql: bool) -> Self {
        match kind {
            "mongodb" => Self::Mongo,
            "redis" => Self::Redis,
            _ if sql => Self::Sql,
            _ => Self::Text,
        }
    }

    /// The syntax colours of `text` by byte range, for code shown without an editor.
    pub fn highlights(self, text: &str, cx: &mut App) -> Vec<(Range<usize>, HighlightStyle)> {
        view::init(cx);
        let theme = cx.theme().highlight_theme.clone();
        if self == Self::Redis {
            return highlight::redis_styles(text, &*theme);
        }
        let name = self.highlighter().name();
        let highlighter = cx
            .default_global::<Highlighters>()
            .0
            .entry(name)
            .or_insert_with(|| SyntaxHighlighter::new(name));
        reparse(highlighter, &Rope::from(text));
        let styles = highlighter.styles(&(0..text.len()), &*theme);
        monaco::lay(styles, &monaco::marks(self, text))
    }

    /// The web's name of the language.
    pub fn id(self) -> &'static str {
        match self {
            Self::Text => "plain",
            Self::Sql => "sql",
            Self::Json => "json",
            Self::Xml => "xml",
            Self::JavaScript => "javascript",
            Self::Yaml => "yaml",
            Self::Markdown => "markdown",
            Self::Mongo => "mongo",
            Self::Redis => "redis",
        }
    }

    pub fn highlighter(self) -> Language {
        match self {
            Self::Text | Self::Redis => Language::Plain,
            Self::Sql => Language::Sql,
            Self::Json => Language::Json,
            Self::Xml => Language::Html,
            Self::JavaScript | Self::Mongo => Language::JavaScript,
            Self::Yaml => Language::Yaml,
            Self::Markdown => Language::Markdown,
        }
    }
}
