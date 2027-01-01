//! Commands of the branch and range review.

use std::path::Path;

use crate::log::RangeSpec;
use crate::path::wire_text;
use crate::{Args, Result, args, invalid};

fn with<const N: usize, const M: usize>(options: [&str; N], operands: [&str; M]) -> Args {
    let mut out = args(options);
    out.extend(args(operands));
    out
}

/// The caller validates both, so that a leading `-` is no flag.
pub fn merge_base_args(a: &str, b: &str) -> Args {
    with(["merge-base"], [a, b])
}

pub fn count_range_args(base: &str, branch: &str) -> Args {
    let range = RangeSpec {
        base: base.to_owned(),
        branch: branch.to_owned(),
    };
    with(["rev-list", "--count"], [&range.token()])
}

pub fn is_ancestor_args(ancestor: &str, descendant: &str) -> Args {
    with(["merge-base", "--is-ancestor"], [ancestor, descendant])
}

/// A diff of two temporary files.
pub fn no_index_diff_args(old: &Path, new: &Path) -> Args {
    let mut out = args([
        "diff",
        "--no-index",
        "--no-color",
        "--no-ext-diff",
        "--no-textconv",
        "--unified=3",
        "--",
    ]);
    out.extend([old.into(), new.into()]);
    out
}

/// Its exit code cannot tell the failure kinds apart.
pub fn origin_head_args() -> Args {
    args(["symbolic-ref", "--short", "refs/remotes/origin/HEAD"])
}

pub fn parse_count(stdout: &[u8]) -> Result<i64> {
    let text = wire_text(stdout);
    text.trim()
        .parse()
        .map_err(|e| invalid!("porcelain: rev-list --count: unparseable output {text:?}: {e}"))
}
