//! `git worktree list --porcelain -z`.

use bstr::BString;

use crate::path::{nfc, wire_text};
use crate::records::cut_first_space;
use crate::{Args, args};

pub fn worktree_list_args() -> Args {
    args(["worktree", "list", "--porcelain", "-z"])
}

/// The listing in lines, which a git older than 2.36 also takes, as a host's image may hold one.
pub fn worktree_list_lines_args() -> Args {
    args(["worktree", "list", "--porcelain"])
}

/// Whether [`worktree_list_lines_args`]'s output lists a worktree at exactly `path`.
pub fn lines_list_worktree(raw: &[u8], path: &[u8]) -> bool {
    raw.split(|&b| b == b'\n')
        .any(|line| line.strip_prefix(b"worktree ") == Some(path))
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WorktreeRecord {
    pub path: BString,
    /// Empty when there is no commit yet.
    pub head: String,
    /// Empty when detached or bare.
    pub branch: String,
    pub bare: bool,
    pub detached: bool,
    pub locked: bool,
    pub locked_reason: String,
    pub prunable: bool,
    pub prunable_reason: String,
}

/// Attribute lines end in NUL and an empty one ends a record; unknown attributes are ignored. A
/// record cut short is still returned.
pub fn parse_worktree_list(raw: &[u8]) -> Vec<WorktreeRecord> {
    let mut records = Vec::new();
    let mut current: Option<WorktreeRecord> = None;
    for line in raw.split(|&b| b == 0) {
        if line.is_empty() {
            records.extend(current.take());
            continue;
        }
        let record = current.get_or_insert_default();
        let (key, value) = cut_first_space(line);
        match key {
            b"worktree" => record.path = nfc(value),
            b"HEAD" => record.head = wire_text(value),
            b"branch" => record.branch = wire_text(value),
            b"bare" => record.bare = true,
            b"detached" => record.detached = true,
            b"locked" => {
                record.locked = true;
                record.locked_reason = wire_text(value);
            }
            b"prunable" => {
                record.prunable = true;
                record.prunable_reason = wire_text(value);
            }
            _ => {}
        }
    }
    records.extend(current);
    records
}
