//! The working tree's file list.

use crate::path::wire_text;
use crate::{Args, args};

/// The empty tree's id depends on the hash algorithm, so git computes it.
pub fn empty_tree_hash_args() -> Args {
    args(["hash-object", "-t", "tree", "/dev/null"])
}

pub fn parse_empty_tree_hash(stdout: &[u8]) -> String {
    wire_text(stdout).trim().to_owned()
}

/// Staged and unstaged changes against `base`: `HEAD`, or the empty tree when unborn.
pub fn working_name_status_args(base: &str) -> Args {
    let mut out = args([
        "diff",
        "--name-status",
        "--ignore-submodules=all",
        "-M",
        "-C",
        "-z",
    ]);
    out.extend([base.into(), "--".into()]);
    out
}
