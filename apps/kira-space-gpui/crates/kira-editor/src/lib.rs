//! The code editor over gpui-component's input and highlighter. Offsets are UTF-8 byte offsets.

// Declared ahead of their first use: Cargo denies an unused dependency.
use anyhow as _;
use kira_core as _;
use kira_i18n as _;
use kira_ui as _;
use lsp_types as _;
use regex as _;
use similar as _;

mod diff;
mod edit;
mod find;
mod highlight;
mod lsp;
mod service;
mod view;
#[cfg(test)]
mod window_tests;

use gpui_component::highlighter::Language;

pub use diff::DiffView;
pub use find::FindQuery;
pub use service::{
    Completion, CompletionKind, CompletionSource, Completions, Diagnostic, Diagnostics, Formatter,
    Hover, HoverSource, Severity,
};
pub use view::{
    AddNextOccurrence, Editor, EditorEvent, EditorOptions, MoveLineDown, MoveLineUp, ToggleComment,
};

/// The languages a Kira editor highlights with a bundled grammar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EditorLanguage {
    #[default]
    Text,
    Sql,
    Json,
    JavaScript,
    Yaml,
    Markdown,
    /// The console's `db.<collection>.<method>()` statements.
    Mongo,
    /// The console's command lines.
    Redis,
}

impl EditorLanguage {
    /// The web's name of the language.
    pub fn id(self) -> &'static str {
        match self {
            Self::Text => "plain",
            Self::Sql => "sql",
            Self::Json => "json",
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
            Self::JavaScript | Self::Mongo => Language::JavaScript,
            Self::Yaml => Language::Yaml,
            Self::Markdown => Language::Markdown,
        }
    }
}
