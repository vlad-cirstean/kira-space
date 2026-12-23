//! Looking a file up in a commit's detail.

use kira_wire::porcelain::{CommitDetail, FileChange};

/// The change at `path` and the parent sha it is a diff against.
pub fn find_change<'a>(
    detail: &'a CommitDetail,
    path: &str,
) -> Option<(&'a FileChange, Option<&'a str>)> {
    let change = detail.files.iter().find(|f| f.path == path)?;
    let base = usize::try_from(detail.parent_index)
        .ok()
        .and_then(|i| detail.parents.get(i));
    Some((change, base.map(String::as_str)))
}
