//! Refname to object id, without upstream, worktree or tag data.

use std::collections::BTreeMap;

use crate::path::wire_text;
use crate::records::{FIELD_DELIM, split_limited_fields};
use crate::{Args, Result, args, invalid};

/// `--format` has no `%x1f` escape, so the byte itself; refnames hold no control characters.
pub fn ref_snapshot_args() -> Args {
    args(["for-each-ref", "--format=%(refname)\x1f%(objectname)"])
}

pub fn parse_ref_snapshot(raw: &[u8]) -> Result<BTreeMap<String, String>> {
    let text = raw.strip_suffix(b"\n").unwrap_or(raw);
    if text.is_empty() {
        return Ok(BTreeMap::new());
    }
    text.split(|&b| b == b'\n')
        .map(|line| {
            let fields = split_limited_fields(line, FIELD_DELIM, 2);
            let [name, id] = fields[..] else {
                return Err(invalid!(
                    "porcelain: ref snapshot record has {} fields, want 2",
                    fields.len()
                ));
            };
            Ok((wire_text(name), wire_text(id)))
        })
        .collect()
}
