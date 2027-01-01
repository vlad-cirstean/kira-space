//! `diff-tree` name-status and numstat lists.

use bstr::{BString, ByteSlice as _};
use kira_wire::porcelain::{FileChange as WireFileChange, FileChangeKind};

use crate::path::wire_text;
use crate::records::split_limited_fields;
use crate::{Args, Result, args, invalid};

pub(crate) fn push_rev_pair(out: &mut Args, from: Option<&str>, to: &str) {
    out.push(from.unwrap_or("--root").into());
    out.push(to.into());
}

fn diff_tree_args(options: &[&str], from: Option<&str>, to: &str) -> Args {
    let mut out = args(["diff-tree", "-r", "--no-commit-id"]);
    out.extend(options.iter().map(Into::into));
    push_rev_pair(&mut out, from, to);
    out
}

/// A commit's file list with rename and copy detection.
pub fn name_status_args(from: Option<&str>, to: &str) -> Args {
    diff_tree_args(&["--name-status", "-M", "-C", "-z"], from, to)
}

/// Without `-C`: a pull request range lists a copy as added, as GitHub does.
pub fn range_name_status_args(from: Option<&str>, to: &str) -> Args {
    diff_tree_args(&["--name-status", "-M", "-z"], from, to)
}

/// Line counts for the path set of [`name_status_args`].
pub fn range_numstat_args(from: Option<&str>, to: &str) -> Args {
    diff_tree_args(&["--numstat", "-M", "-C", "-z"], from, to)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileChange {
    pub kind: FileChangeKind,
    pub path: BString,
    pub original_path: Option<BString>,
    pub similarity: Option<i64>,
}

impl FileChange {
    pub fn wire(&self) -> WireFileChange {
        WireFileChange {
            kind: self.kind.clone(),
            path: wire_text(&self.path),
            original_path: self.original_path.as_deref().map(|p| wire_text(p)),
            similarity: self.similarity,
        }
    }
}

/// One numstat row, keyed by its new path. A binary row counts no lines.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NumstatEntry {
    pub path: BString,
    /// Set for a rename or copy.
    pub original_path: Option<BString>,
    pub added: i64,
    pub deleted: i64,
    pub binary: bool,
}

fn counts(added: &[u8], deleted: &[u8]) -> Result<NumstatEntry> {
    if added == b"-" && deleted == b"-" {
        return Ok(NumstatEntry {
            binary: true,
            ..NumstatEntry::default()
        });
    }
    let number = |text: &[u8], what: &str| -> Result<i64> {
        let text = wire_text(text);
        text.parse()
            .map_err(|e| invalid!("porcelain: numstat {what} {text:?}: {e}"))
    };
    Ok(NumstatEntry {
        added: number(added, "additions")?,
        deleted: number(deleted, "deletions")?,
        ..NumstatEntry::default()
    })
}

/// NUL-split numstat records. A rename row has an empty path and takes the two records after it,
/// by position.
pub fn parse_numstat_records<R: AsRef<[u8]>>(records: &[R]) -> Result<Vec<NumstatEntry>> {
    let mut out = Vec::new();
    let mut rest = records.iter().map(AsRef::as_ref).enumerate();
    while let Some((i, record)) = rest.next() {
        let fields = split_limited_fields(record, b'\t', 3);
        let [added, deleted, path] = fields[..] else {
            return Err(invalid!(
                "porcelain: numstat record {:?} has {} tab fields, want 3",
                record.as_bstr(),
                fields.len()
            ));
        };
        let (original_path, path) = if path.is_empty() {
            let (Some((_, original)), Some((_, path))) = (rest.next(), rest.next()) else {
                return Err(invalid!(
                    "porcelain: numstat record set ends mid-rename at index {i}"
                ));
            };
            (Some(original.into()), path)
        } else {
            (None, path)
        };
        out.push(NumstatEntry {
            path: path.into(),
            original_path,
            ..counts(added, deleted)?
        });
    }
    Ok(out)
}

/// `--name-status -z`: a type letter, then one path (`A M D T U`) or two (`R C`).
pub fn parse_name_status_records<R: AsRef<[u8]>>(records: &[R]) -> Result<Vec<FileChange>> {
    let mut out = Vec::new();
    let mut rest = records.iter().map(AsRef::as_ref).enumerate();
    while let Some((i, code)) = rest.next() {
        let Some((&letter, score)) = code.split_first() else {
            return Err(invalid!(
                "porcelain: empty name-status type record at index {i}"
            ));
        };
        let kind = match letter {
            b'A' => FileChangeKind::ADDED,
            b'M' => FileChangeKind::MODIFIED,
            b'D' => FileChangeKind::DELETED,
            b'T' => FileChangeKind::TYPE_CHANGED,
            b'U' => FileChangeKind::UNMERGED,
            b'R' => FileChangeKind::RENAMED,
            b'C' => FileChangeKind::COPIED,
            _ => {
                return Err(invalid!(
                    "porcelain: unrecognised name-status letter {:?}",
                    code.as_bstr()
                ));
            }
        };
        let change = if matches!(letter, b'R' | b'C') {
            let (Some((_, original)), Some((_, path))) = (rest.next(), rest.next()) else {
                return Err(invalid!(
                    "porcelain: name-status record set ends mid-{} at index {i}",
                    char::from(letter)
                ));
            };
            let similarity = if score.is_empty() {
                0
            } else {
                wire_text(score).parse().map_err(|e| {
                    invalid!(
                        "porcelain: name-status similarity {:?}: {e}",
                        code.as_bstr()
                    )
                })?
            };
            FileChange {
                kind,
                path: path.into(),
                original_path: Some(original.into()),
                similarity: Some(similarity),
            }
        } else {
            let (_, path) = rest.next().ok_or_else(|| {
                invalid!(
                    "porcelain: name-status record set ends after {:?} at index {i}",
                    code.as_bstr()
                )
            })?;
            FileChange {
                kind,
                path: path.into(),
                original_path: None,
                similarity: None,
            }
        };
        out.push(change);
    }
    Ok(out)
}
