//! What is asked and what is answered.

use std::fmt;

use kira_files::FileError;

/// A search with the find widget's options.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Query {
    pub query: String,
    pub regex: bool,
    pub case_sensitive: bool,
    pub whole_word: bool,
}

/// One match. Lines and columns count from 1; columns and preview offsets are UTF-16 units.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Match {
    pub line: usize,
    pub column: usize,
    pub end_column: usize,
    pub preview: String,
    pub preview_match_start: usize,
    pub preview_match_end: usize,
    pub truncated_start: bool,
    pub truncated_end: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileMatches {
    /// Slash path under the root.
    pub path: String,
    pub matches: Vec<Match>,
    /// This file has more matches than are listed.
    pub truncated: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub files_scanned: usize,
    pub files_matched: usize,
    /// Binary, too large, one line too long, unreadable or outside the root.
    pub files_skipped: usize,
    pub matches: usize,
    /// The run reached its match limit and stopped early.
    pub truncated: bool,
}

#[derive(Debug)]
pub enum SearchError {
    EmptyQuery,
    /// The pattern library's text.
    Pattern(String),
    Walk(FileError),
    Cancelled,
}

impl fmt::Display for SearchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyQuery => f.write_str("query is required"),
            Self::Pattern(why) => write!(f, "invalid pattern: {why}"),
            Self::Walk(error) => error.fmt(f),
            Self::Cancelled => f.write_str("cancelled"),
        }
    }
}

impl std::error::Error for SearchError {}

impl From<FileError> for SearchError {
    fn from(error: FileError) -> Self {
        Self::Walk(error)
    }
}
