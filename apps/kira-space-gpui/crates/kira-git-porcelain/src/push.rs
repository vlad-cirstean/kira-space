//! `git push --porcelain`.

use crate::path::wire_text;
use crate::{Args, args};

pub fn push_porcelain_args(remote: &str, refspec: &str) -> Args {
    let mut out = args(["push", "--porcelain"]);
    out.extend([remote.into(), refspec.into()]);
    out
}

/// The third column of the ref line: `a1b2c3d..e4f5a6b`, `[new branch]` or `[up to date]`.
pub fn push_summary(raw: &[u8]) -> Option<String> {
    raw.split(|&b| b == b'\n')
        .find_map(|line| line.split(|&b| b == b'\t').nth(2))
        .map(|column| wire_text(column).trim().to_owned())
}
