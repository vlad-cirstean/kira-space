//! `merge-tree --write-tree` predictions.

use bstr::BString;

use crate::path::wire_text;
use crate::{Args, Result, args, invalid};

/// A revert prediction supplies a merge base.
pub fn merge_tree_args(base: &str, other: &str, merge_base: Option<&str>) -> Args {
    let mut out = args([
        "merge-tree",
        "--write-tree",
        "--messages",
        "--name-only",
        "-z",
    ]);
    out.extend(merge_base.map(|sha| format!("--merge-base={sha}").into()));
    out.extend([base.into(), other.into()]);
    out
}

/// Exit 0 and 1 are real outcomes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MergePrediction {
    Clean {
        tree_id: String,
        messages: Vec<String>,
    },
    Conflicts {
        paths: Vec<BString>,
        messages: Vec<String>,
    },
}

/// The `-z` output of an exit 0 or 1.
pub fn parse_merge_tree_output(stdout: &[u8], exit_code: i32) -> Result<MergePrediction> {
    if exit_code != 0 && exit_code != 1 {
        return Err(invalid!(
            "porcelain: merge-tree exited {exit_code}, not a clean/conflict result"
        ));
    }
    if stdout.is_empty() {
        return Err(invalid!("porcelain: merge-tree produced no output"));
    }
    let mut fields = stdout
        .strip_suffix(b"\0")
        .unwrap_or(stdout)
        .split(|&b| b == 0);
    let tree_id = wire_text(fields.next().unwrap_or_default());
    let mut rest = fields.collect::<Vec<_>>().into_iter();
    let mut paths = Vec::new();
    let mut terminated = false;
    for field in rest.by_ref() {
        if field.is_empty() {
            terminated = true;
            break;
        }
        paths.push(BString::from(field));
    }
    if !paths.is_empty() && !terminated && rest.len() == 0 {
        return Err(invalid!(
            "porcelain: merge-tree path list never reached its terminator"
        ));
    }
    let mut messages = Vec::new();
    // A message record: a path count, that many paths, a type, the text.
    while let Some(count) = rest.next() {
        let count: usize = wire_text(count).parse().map_err(|_| {
            invalid!(
                "porcelain: merge-tree message record has an invalid path count {:?}",
                wire_text(count)
            )
        })?;
        let need = count.saturating_add(2);
        if rest.len() < need {
            return Err(invalid!(
                "porcelain: merge-tree message record truncated (wanted {need} fields, got {})",
                rest.len()
            ));
        }
        messages.extend(rest.nth(need - 1).map(wire_text));
    }
    Ok(if exit_code == 0 {
        MergePrediction::Clean { tree_id, messages }
    } else {
        MergePrediction::Conflicts { paths, messages }
    })
}
