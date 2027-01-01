//! `git status --porcelain=v2`.

use bstr::{BString, ByteSlice as _};

use crate::path::wire_text;
use crate::records::split_limited_fields;
use crate::{Args, Result, args, invalid};

/// `--untracked-files=normal`, never `all`, so ignored files stay out of the preflight set.
/// Submodules are ignored: git would run status inside each populated one, whose config (a clean
/// filter) an agent writes.
pub fn status_args() -> Args {
    args([
        "status",
        "--porcelain=v2",
        "--branch",
        "--untracked-files=normal",
        "--ignore-submodules=all",
        "-z",
    ])
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BranchInfo {
    /// Empty when unborn.
    pub oid: String,
    pub unborn: bool,
    pub detached: bool,
    /// Empty when detached.
    pub head_name: String,
    pub upstream: Option<String>,
    /// Commits ahead of and behind the upstream.
    pub ahead_behind: Option<(i64, i64)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryKind {
    Ordinary,
    Renamed,
    Unmerged,
    Untracked,
    Ignored,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatusEntry {
    pub kind: EntryKind,
    /// XY's first letter, `.` when unchanged.
    pub staged: u8,
    pub unstaged: u8,
    pub path: BString,
    /// Renamed entries only, as `copy` and `similarity`.
    pub original_path: BString,
    pub copy: bool,
    pub similarity: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StatusResult {
    pub branch: BranchInfo,
    pub entries: Vec<StatusEntry>,
}

fn branch_header(lines: &[&[u8]]) -> BranchInfo {
    let mut info = BranchInfo {
        detached: true,
        ..BranchInfo::default()
    };
    for line in lines {
        if let Some(value) = line.strip_prefix(b"branch.oid ") {
            if value == b"(initial)" {
                info.unborn = true;
            } else {
                info.oid = wire_text(value);
            }
        } else if let Some(value) = line.strip_prefix(b"branch.head ") {
            info.detached = value == b"(detached)";
            if !info.detached {
                info.head_name = wire_text(value);
            }
        } else if let Some(value) = line.strip_prefix(b"branch.upstream ") {
            info.upstream = Some(wire_text(value));
        } else if let Some(value) = line.strip_prefix(b"branch.ab ") {
            info.ahead_behind = ahead_behind(value).or(info.ahead_behind);
        }
    }
    info
}

fn ahead_behind(value: &[u8]) -> Option<(i64, i64)> {
    let (ahead, behind) = value.to_str().ok()?.split_once(' ')?;
    let count = |text: &str, sign: char| -> Option<i64> {
        let digits = text.strip_prefix(sign)?;
        digits.bytes().all(|b| b.is_ascii_digit()).then_some(())?;
        digits.parse().ok()
    };
    Some((count(ahead, '+')?, count(behind, '-')?))
}

/// The record's `n` space-separated fields, the path last and free to hold spaces.
fn fields(record: &[u8], n: usize, marker: char) -> Result<Vec<&[u8]>> {
    let fields = split_limited_fields(record, b' ', n);
    if fields.len() != n {
        return Err(invalid!(
            "porcelain: status '{marker}' record has {} fields, want {n}",
            fields.len()
        ));
    }
    Ok(fields)
}

fn entry(kind: EntryKind, xy: &[u8], path: &[u8]) -> StatusEntry {
    StatusEntry {
        kind,
        staged: xy.first().copied().unwrap_or(b'.'),
        unstaged: xy.get(1).copied().unwrap_or(b'.'),
        path: path.into(),
        original_path: BString::default(),
        copy: false,
        similarity: 0,
    }
}

/// [`status_args`]' NUL-split records. A `2` row's original path is the record after it.
pub fn parse_status<R: AsRef<[u8]>>(records: &[R]) -> Result<StatusResult> {
    let mut headers = Vec::new();
    let mut entries = Vec::new();
    let mut records = records.iter().map(AsRef::as_ref);
    while let Some(record) = records.next() {
        let Some(&marker) = record.first() else {
            continue;
        };
        let rest = record.get(2..);
        match marker {
            b'#' => headers.extend(rest),
            b'1' => {
                let f = fields(record, 9, '1')?;
                entries.push(entry(EntryKind::Ordinary, f[1], f[8]));
            }
            b'2' => {
                let original = records.next().ok_or_else(|| {
                    invalid!("porcelain: status '2' record missing its originalPath chunk")
                })?;
                let f = fields(record, 10, '2')?;
                let score = f[8];
                entries.push(StatusEntry {
                    original_path: original.into(),
                    copy: score.first() == Some(&b'C'),
                    similarity: score
                        .get(1..)
                        .and_then(|s| s.to_str().ok())
                        .and_then(|s| s.parse().ok())
                        .unwrap_or(0),
                    ..entry(EntryKind::Renamed, f[1], f[9])
                });
            }
            b'u' => {
                let f = fields(record, 11, 'u')?;
                entries.push(entry(EntryKind::Unmerged, f[1], f[10]));
            }
            b'?' => entries.extend(rest.map(|path| entry(EntryKind::Untracked, b"", path))),
            b'!' => entries.extend(rest.map(|path| entry(EntryKind::Ignored, b"", path))),
            other => {
                return Err(invalid!(
                    "porcelain: unrecognised status record marker {:?}",
                    char::from(other)
                ));
            }
        }
    }
    Ok(StatusResult {
        branch: branch_header(&headers),
        entries,
    })
}
