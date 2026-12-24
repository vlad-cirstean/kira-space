//! The code editor over gpui-component's input and highlighter. Offsets are UTF-8 byte offsets.

// Declared ahead of their first use: Cargo denies an unused dependency.
use anyhow as _;
use lsp_types as _;
use regex as _;
use similar as _;

mod diff;
mod edit;
mod find;
mod find_panel;
mod fitted;
mod highlight;
mod lsp;
mod service;
mod view;
#[cfg(test)]
mod window_tests;

use gpui::{App, HighlightStyle};
use gpui_component::ActiveTheme as _;
use gpui_component::highlighter::{Language, SyntaxHighlighter};
use gpui_component::input::Rope;
use std::ops::Range;

pub use diff::DiffView;
pub use find::FindQuery;
pub use fitted::FittedCode;
pub use service::{
    Completion, CompletionKind, CompletionSource, Completions, Diagnostic, Diagnostics, Formatter,
    Hover, HoverSource, Severity,
};
pub use view::{
    AddNextOccurrence, Editor, EditorEvent, EditorOptions, Find, MoveLineDown, MoveLineUp,
    ToggleComment,
};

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
        let theme = &*cx.theme().highlight_theme;
        if self == Self::Redis {
            return highlight::redis_styles(text, theme);
        }
        let mut highlighter = SyntaxHighlighter::new(self.highlighter().name());
        highlighter.update(None, &Rope::from(text), None);
        highlighter.styles(&(0..text.len()), theme)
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
