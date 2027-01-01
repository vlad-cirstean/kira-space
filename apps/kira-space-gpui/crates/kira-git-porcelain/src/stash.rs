//! `git stash list` with its numstat.

use std::collections::BTreeMap;
use std::ffi::OsString;

use bstr::ByteSlice as _;
use kira_wire::porcelain::StashEntry;

use crate::diff_tree::parse_numstat_records;
use crate::log::parents;
use crate::path::wire_text;
use crate::records::{FIELD_DELIM, RecordSplitter, split_limited_fields};
use crate::{Args, Result, args, invalid};

/// `%gd` (the index), `%H`, `%P` (base, index, untracked), `%at`, and `%gs` last: git keeps a
/// literal 0x1f of the HEAD subject.
pub const STASH_FORMAT: &str = "%gd%x1f%H%x1f%P%x1f%at%x1f%gs";
const FIELD_COUNT: usize = 5;

pub fn stash_list_args() -> Args {
    let mut out = args(["stash", "list", "-z", "--numstat", "-M", "-C"]);
    out.push(format!("--format={STASH_FORMAT}").into());
    out
}

/// One batch for every base's subject: `%gs` names the stash commit's only.
pub fn stash_base_subject_args(shas: &[&str]) -> Args {
    let mut out = args(["log", "--no-walk", "--format=%H%x1f%s", "-z"]);
    out.extend(shas.iter().map(OsString::from));
    out.push("--".into());
    out
}

/// The files of the untracked helper commit.
pub fn stash_untracked_ls_tree_args(sha: &str) -> Args {
    let mut out = args(["ls-tree", "-r", "--name-only", "-z"]);
    out.push(sha.into());
    out
}

/// The `WIP on <b>: ` or `On <b>: ` prefix; none for a detached stash. `%gs`, not `%s`, survives
/// `stash store`.
fn branch_of(message: &str) -> Option<String> {
    ["WIP on ", "On "]
        .into_iter()
        .find_map(|prefix| message.strip_prefix(prefix)?.split_once(": "))
        .map(|(branch, _)| branch)
        .filter(|&branch| branch != "(no branch)")
        .map(str::to_owned)
}

fn stash_index(selector: &str) -> Result<i64> {
    let number = selector
        .strip_prefix("stash@{")
        .and_then(|rest| rest.strip_suffix('}'))
        .ok_or_else(|| invalid!("porcelain: stash list: malformed reflog selector {selector:?}"))?;
    number
        .parse()
        .map_err(|e| invalid!("porcelain: stash list: reflog selector {selector:?}: {e}"))
}

fn is_header(record: &[u8]) -> bool {
    record.starts_with(b"stash@{")
}

/// How many of `records` belong to the header before them. Rename paths go by position, so a file
/// named `stash@{0}` is no header.
fn numstat_len(records: &[Vec<u8>]) -> usize {
    let mut i = 0;
    while let Some(record) = records.get(i) {
        let record = match record.strip_prefix(b"\n") {
            Some(rest) if i == 0 => rest,
            _ => record,
        };
        let fields = split_limited_fields(record, b'\t', 3);
        if fields.len() == 3 && fields[2].is_empty() {
            // A truncated rename is left for the numstat parser to report.
            if i + 2 >= records.len() {
                break;
            }
            i += 3;
        } else if is_header(record) {
            break;
        } else {
            i += 1;
        }
    }
    i
}

/// [`stash_list_args`]' output; a base missing in `subjects` has an empty subject.
pub fn parse_stash_list(
    raw: &[u8],
    subjects: &BTreeMap<String, String>,
) -> Result<Vec<StashEntry>> {
    let mut records = RecordSplitter::split_all(raw, 0, "stash list")?;
    let mut out = Vec::new();
    let mut i = 0;
    while i < records.len() {
        let header = &records[i];
        if !is_header(header) {
            return Err(invalid!(
                "porcelain: stash list: record {i} is not a header: {:?}",
                header.as_bstr()
            ));
        }
        let fields = split_limited_fields(header, FIELD_DELIM, FIELD_COUNT);
        let [selector, sha, parent_field, at, message] = fields[..] else {
            return Err(invalid!(
                "porcelain: stash list: header record has {} fields, want {FIELD_COUNT}",
                fields.len()
            ));
        };
        let index = stash_index(&wire_text(selector))?;
        let sha = wire_text(sha);
        let mut parents = parents(parent_field).into_iter();
        let base_sha = parents
            .next()
            .ok_or_else(|| invalid!("porcelain: stash list: entry {sha} has no parents"))?;
        let index_sha = parents.next().unwrap_or_default();
        let untracked_sha = parents.next();
        let timestamp = wire_text(at)
            .parse()
            .map_err(|e| invalid!("porcelain: stash list: entry {sha}: timestamp: {e}"))?;
        let message = wire_text(message);

        i += 1;
        let taken = numstat_len(&records[i..]);
        if let Some(first) = records.get_mut(i).filter(|_| taken > 0)
            && first.first() == Some(&b'\n')
        {
            first.remove(0);
        }
        let numstat = parse_numstat_records(&records[i..i + taken])
            .map_err(|e| invalid!("porcelain: stash list: entry {sha}: {e}"))?;
        i += taken;

        out.push(StashEntry {
            index,
            sha,
            base_subject: subjects.get(&base_sha).cloned().unwrap_or_default(),
            base_sha,
            index_sha,
            included_untracked: untracked_sha.is_some(),
            untracked_sha,
            branch: branch_of(&message),
            message,
            timestamp,
            file_count: i64::try_from(numstat.len()).unwrap_or(i64::MAX),
        });
    }
    Ok(out)
}

pub fn parse_stash_base_subjects(raw: &[u8]) -> Result<BTreeMap<String, String>> {
    RecordSplitter::split_all(raw, 0, "stash base subjects")?
        .iter()
        .map(|record| {
            let fields = split_limited_fields(record, FIELD_DELIM, 2);
            let [sha, subject] = fields[..] else {
                return Err(invalid!(
                    "porcelain: stash base subjects: record {:?} has {} fields, want 2",
                    record.as_bstr(),
                    fields.len()
                ));
            };
            Ok((wire_text(sha), wire_text(subject)))
        })
        .collect()
}
