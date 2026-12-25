//! What a language plugs into the editor. The editor knows no language rules of its own.

use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompletionKind {
    Variable,
    Method,
    Function,
    Class,
    Keyword,
    Property,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Completion {
    pub label: String,
    /// Inserted text when it differs from `label`, such as a quoted identifier.
    pub insert: Option<String>,
    pub detail: Option<String>,
    pub kind: Option<CompletionKind>,
    /// Higher sorts first among equal matches.
    pub boost: i32,
    /// `insert` is a snippet with `$0` as the last cursor stop.
    pub snippet: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Completions {
    /// Where the replacement starts; it ends at the cursor.
    pub from: usize,
    pub options: Vec<Completion>,
    /// A partial list: ask again as the word grows.
    pub incomplete: bool,
}

pub trait CompletionSource {
    /// `explicit`: the user asked, so a bare cursor may offer something.
    fn complete(&self, text: &str, offset: usize, explicit: bool) -> Option<Completions>;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hover {
    pub range: Range<usize>,
    /// Line 0 is the title, the rest a monospace detail list. Plain text: it may hold database
    /// content, which is never read as markup.
    pub lines: Vec<String>,
    pub value: Option<String>,
}

pub trait HoverSource {
    fn hover(&self, text: &str, offset: usize, cx: &gpui::App) -> Option<Hover>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub range: Range<usize>,
    pub message: String,
    pub severity: Severity,
}

/// The lint of one document.
pub trait Diagnostics {
    fn diagnose(&self, text: &str) -> Vec<Diagnostic>;
}

pub trait Formatter {
    /// The formatted document, or why it cannot be formatted.
    fn format(&self, text: &str) -> Result<String, String>;
}
