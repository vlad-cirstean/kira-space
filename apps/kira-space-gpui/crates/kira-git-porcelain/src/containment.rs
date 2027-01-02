//! Is a branch's work already upstream: `cherry` and `patch-id`.

use std::ffi::OsString;

use crate::path::wire_text;
use crate::{Args, args};

/// Commits of `head` in neither `upstream` nor `limit`, `-` when upstream has an equal patch.
pub fn cherry_args(upstream: &str, head: &str, limit: &str) -> Args {
    let mut out = args(["cherry"]);
    out.extend([upstream, head, limit].map(OsString::from));
    out
}

/// The `+` and `-` lines.
pub fn parse_cherry(stdout: &[u8]) -> (usize, usize) {
    let count = |mark: &[u8]| {
        stdout
            .split(|&b| b == b'\n')
            .filter(|line| line.starts_with(mark))
            .count()
    };
    (count(b"+ "), count(b"- "))
}

/// The full names of the refs among `among` that are ancestors of `tip`, one a line.
pub fn merged_refs_args(tip: &str, among: &[String]) -> Args {
    let mut out = args(["for-each-ref", "--format=%(refname)"]);
    out.push(format!("--merged={tip}").into());
    out.extend(among.iter().map(OsString::from));
    out
}

/// The pull-request diff `base...tip`, as a squash-merge comparison patch-ids it.
pub fn three_dot_diff_args(base: &str, tip: &str) -> Args {
    let mut out = args(["diff", "--no-color", "--no-ext-diff", "--no-textconv"]);
    out.push(format!("{base}...{tip}").into());
    out
}

/// The input `patch-id` reads.
pub fn log_patch_args(rev: &str, n: usize) -> Args {
    let mut out = args([
        "log",
        "--no-merges",
        "-p",
        "--no-color",
        "--no-ext-diff",
        "--no-textconv",
        "-n",
    ]);
    out.extend([n.to_string().into(), rev.into(), "--".into()]);
    out
}

/// `--stable`: ids do not change with file order.
pub fn patch_id_args() -> Args {
    args(["patch-id", "--stable"])
}

/// The first field of each line.
pub fn parse_patch_ids(stdout: &[u8]) -> Vec<String> {
    wire_text(stdout)
        .lines()
        .filter_map(|line| line.split_whitespace().next())
        .map(str::to_owned)
        .collect()
}
