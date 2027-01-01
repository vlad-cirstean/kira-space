//! A local branch's creation entry.

use crate::path::wire_text;
use crate::{Args, args};

/// `log -g` reads through git, so a reftable repository works.
pub fn created_from_args(branch: &str) -> Args {
    let mut out = args(["log", "-g", "--format=%gs"]);
    out.extend([format!("refs/heads/{branch}").into(), "--".into()]);
    out
}

/// The start point in the oldest entry; none when that entry is no create (reflog off, expired,
/// or the branch was renamed or reset).
pub fn parse_created_from(out: &[u8]) -> Option<String> {
    let text = wire_text(out);
    let oldest = text
        .split('\n')
        .rev()
        .map(str::trim)
        .find(|line| !line.is_empty())?;
    let from = oldest.strip_prefix("branch: Created from ")?.trim();
    (!from.is_empty()).then(|| from.to_owned())
}
