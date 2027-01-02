//! Every path whose base name holds a text, case and composition aside.

use std::path::Path;

use kira_files::{Flow, Service, WalkOptions};
use tokio_util::sync::CancellationToken;
use unicode_normalization::UnicodeNormalization as _;

use crate::query::SearchError;

/// The cap of one answer.
pub const MAX_FOUND: usize = 200_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FoundPath {
    /// Slash path under the root.
    pub path: String,
    pub dir: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FoundPaths {
    pub paths: Vec<FoundPath>,
    /// More than [`MAX_FOUND`] paths matched.
    pub truncated: bool,
}

/// Composed, then lowered one character to one.
fn fold(name: &str) -> String {
    name.nfc()
        .map(|c| c.to_lowercase().next().unwrap_or(c))
        .collect()
}

/// In walk order.
pub fn find(
    files: &Service,
    query: &str,
    cancel: &CancellationToken,
) -> Result<FoundPaths, SearchError> {
    let wanted = fold(query);
    let mut found = FoundPaths::default();
    let options = WalkOptions {
        skip_unreadable: true,
        ..WalkOptions::default()
    };
    files.walk(Path::new("."), &options, |entry| {
        if cancel.is_cancelled() {
            return Err(SearchError::Cancelled);
        }
        let path = Path::new(&entry.name);
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        if !fold(&name).contains(&wanted) {
            return Ok(Flow::Continue);
        }
        if found.paths.len() == MAX_FOUND {
            found.truncated = true;
            return Ok(Flow::SkipAll);
        }
        found.paths.push(FoundPath {
            path: path.to_string_lossy().into_owned(),
            dir: entry.info.is_dir(),
        });
        Ok(Flow::Continue)
    })?;
    Ok(found)
}
