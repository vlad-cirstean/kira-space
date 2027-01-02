//! Content search and name find over a rooted file tree on disk. Everything under the root is
//! read, `.git` and ignored folders included; a symlinked folder is never entered. Also the
//! commit matcher.

#![forbid(unsafe_code)]

mod find;
mod pattern;
mod preview;
mod query;
mod scan;
#[cfg(test)]
mod tests;
mod translate;
mod utf16;

pub use find::{FoundPath, FoundPaths, MAX_FOUND, find};
pub use pattern::{
    CommitFields, CommitPattern, CommitQuery, Compiled, CompiledQuery, SearchField,
    compile_commit_query, match_commit_fields,
};
pub use query::{FileMatches, Match, Query, SearchError, Stats};
pub use scan::{MAX_MATCHES, MAX_MATCHES_PER_FILE, search, validate};
