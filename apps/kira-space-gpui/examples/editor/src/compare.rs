//! Two texts to a `DiffState`: the library parses patches only, so a unified patch bridges them.

use anyhow::{Result, anyhow};
use gpui_component::diff::DiffFile;
use similar::TextDiff;

/// Enough context that every unchanged line is inside a hunk, so folds can expand.
const ALL_CONTEXT: usize = usize::MAX / 4;

pub(crate) enum Compared {
    Same,
    Files(Vec<DiffFile>),
}

pub(crate) fn compare(a: &str, b: &str, name: &str) -> Result<Compared> {
    if a == b {
        return Ok(Compared::Same);
    }
    let patch = TextDiff::from_lines(a, b)
        .unified_diff()
        .context_radius(ALL_CONTEXT)
        .header(&format!("a/{name}"), &format!("b/{name}"))
        .to_string();
    let files =
        DiffFile::parse(&patch).map_err(|e| anyhow!("patch line {}: {}", e.line(), e.message()))?;
    Ok(Compared::Files(
        files.into_iter().map(|f| f.with_language("sql")).collect(),
    ))
}
