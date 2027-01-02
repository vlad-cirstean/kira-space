//! Argument lists of the writes and of the reads that go with them. No policy: what may run is the
//! caller's check.

use std::ffi::{OsStr, OsString};

use crate::{Args, args};

fn with<const N: usize>(head: [&str; N], tail: &[&str]) -> Args {
    let mut out = args(head);
    out.extend(tail.iter().map(OsString::from));
    out
}

/// `--no-guess` stops git silently creating a tracking branch for `origin/topic`.
pub fn switch_args(branch: &str, discard: bool) -> Args {
    match discard {
        true => with(["switch", "--no-guess", "--discard-changes"], &[branch]),
        false => with(["switch", "--no-guess"], &[branch]),
    }
}

/// The local branch of a remote-only one, made on purpose.
pub fn switch_track_args(branch: &str, remote_ref: &str) -> Args {
    with(
        ["switch", "--no-guess", "-c"],
        &[branch, "--track", remote_ref],
    )
}

pub fn switch_detach_args(target: &str, discard: bool) -> Args {
    match discard {
        true => with(
            ["switch", "--no-guess", "--discard-changes", "--detach"],
            &[target],
        ),
        false => with(["switch", "--no-guess", "--detach"], &[target]),
    }
}

/// Leaves the branch for its commit without touching files.
pub fn detach_head_args() -> Args {
    args(["switch", "--no-guess", "--detach"])
}

/// The remote-tracking start point sets up tracking.
pub fn switch_create_tracking_args(branch: &str, upstream: &str, discard: bool) -> Args {
    match discard {
        true => with(["switch", "--discard-changes", "-c"], &[branch, upstream]),
        false => with(["switch", "-c"], &[branch, upstream]),
    }
}

/// The paths a checkout of `target` would rewrite relative to `HEAD`.
pub fn rewritten_paths_args(target: &str) -> Args {
    with(["diff", "--name-only", "-z", "HEAD"], &[target, "--"])
}

pub fn branch_create_args(name: &str, start_point: &str) -> Args {
    with(["branch"], &[name, start_point])
}

/// Git moves the ref only while it holds `old`.
pub fn fast_forward_ref_args(reference: &str, new: &str, old: &str) -> Args {
    with(["update-ref"], &[reference, new, old])
}

pub fn branch_create_and_switch_args(name: &str, start_point: &str) -> Args {
    with(["switch", "-c"], &[name, start_point])
}

pub fn branch_set_upstream_args(name: &str, upstream: &str) -> Args {
    let mut out = args(["branch"]);
    out.push(format!("--set-upstream-to={upstream}").into());
    out.push(name.into());
    out
}

pub fn branch_unset_upstream_args(name: &str) -> Args {
    with(["branch", "--unset-upstream"], &[name])
}

pub fn branch_delete_args(name: &str, force: bool) -> Args {
    with(["branch", if force { "-D" } else { "-d" }], &[name])
}

pub fn branch_rename_args(from: &str, to: &str) -> Args {
    with(["branch", "-m"], &[from, to])
}

/// A message always re-supplies `-a -m`, as `-f` would downgrade an annotated tag.
pub fn tag_create_args(name: &str, target: &str, message: Option<&str>, force: bool) -> Args {
    let mut out = args(["tag"]);
    if force {
        out.push("-f".into());
    }
    if let Some(message) = message {
        out.extend(["-a".into(), "-m".into(), message.into()]);
    }
    out.extend([name.into(), target.into()]);
    out
}

pub fn tag_delete_args(name: &str) -> Args {
    with(["tag", "-d"], &[name])
}

/// `--progress` always, as the child is never a terminal.
pub fn fetch_args(remote: &str, prune: bool, prune_tags: bool) -> Args {
    let mut out = args(["fetch", "--progress"]);
    if prune {
        out.push("--prune".into());
    }
    if prune_tags {
        out.push("--prune-tags".into());
    }
    out.push(remote.into());
    out
}

/// A pull's first step: only the branch to integrate, so never `--prune-tags`.
pub fn fetch_refspec_args(remote: &str, branch: &str, prune: bool) -> Args {
    let mut out = fetch_args(remote, prune, false);
    out.push(format!("refs/heads/{branch}:refs/remotes/{remote}/{branch}").into());
    out
}

/// Exactly these refspecs, never pruning.
pub fn fetch_refspecs_args(remote: &str, refspecs: &[&str]) -> Args {
    let mut out = with(["fetch", "--progress"], &[remote]);
    out.extend(refspecs.iter().map(OsString::from));
    out
}

pub fn merge_ff_only_args(upstream: &str) -> Args {
    with(["merge", "--ff-only"], &[upstream])
}

/// There is no commit message editor.
pub fn merge_args(upstream: &str) -> Args {
    with(["merge", "--no-edit"], &[upstream])
}

pub fn rebase_args(upstream: &str, rebase_merges: bool) -> Args {
    match rebase_merges {
        true => with(["rebase", "--rebase-merges"], &[upstream]),
        false => with(["rebase"], &[upstream]),
    }
}

// The explicit commit-ish of the worktree forms stops git making a branch named after the path;
// `--` guards a path that starts with `-`.

pub fn worktree_add_existing_branch_args(path: &OsStr, branch: &str) -> Args {
    let mut out = args(["worktree", "add", "--"]);
    out.extend([path.to_owned(), branch.into()]);
    out
}

pub fn worktree_add_new_branch_args(path: &OsStr, branch: &str, start_point: &str) -> Args {
    let mut out = with(["worktree", "add", "-b"], &[branch, "--"]);
    out.extend([path.to_owned(), start_point.into()]);
    out
}

pub fn worktree_add_detach_args(path: &OsStr, commitish: &str) -> Args {
    let mut out = args(["worktree", "add", "--detach", "--"]);
    out.extend([path.to_owned(), commitish.into()]);
    out
}

pub fn worktree_remove_args(path: &OsStr, force: bool) -> Args {
    let mut out = args(["worktree", "remove"]);
    if force {
        out.push("--force".into());
    }
    out.push(path.to_owned());
    out
}

/// Prefix of every auto stash message; git adds `On <branch>: ` before it.
pub const AUTO_STASH_MESSAGE_PREFIX: &str = "auto-stash: ";

/// One line: readers of the stash list take the reflog subject.
pub fn auto_stash_message(target: &str) -> String {
    format!("{AUTO_STASH_MESSAGE_PREFIX}switching to {target}")
}

/// Each path is taken literally, with its bytes.
pub fn stash_push_args<P: AsRef<OsStr>>(
    message: Option<&str>,
    include_untracked: bool,
    keep_index: bool,
    paths: &[P],
) -> Args {
    let mut out = args(["stash", "push"]);
    if include_untracked {
        out.push("-u".into());
    }
    if keep_index {
        out.push("-k".into());
    }
    if let Some(message) = message {
        out.extend(["-m".into(), message.into()]);
    }
    if !paths.is_empty() {
        out.push("--".into());
        out.extend(paths.iter().map(|path| {
            let mut literal = OsString::from(":(literal)");
            literal.push(path);
            literal
        }));
    }
    out
}

/// `apply` takes a raw object name.
pub fn stash_apply_args(sha: &str, restore_index: bool) -> Args {
    let mut out = args(["stash", "apply"]);
    if restore_index {
        out.push("--index".into());
    }
    out.push(sha.into());
    out
}

fn stash_ref(index: i64) -> String {
    format!("stash@{{{index}}}")
}

/// `pop` refuses an object name: the caller checks [`stash_rev_parse_args`] first.
pub fn stash_pop_args(index: i64, restore_index: bool) -> Args {
    let mut out = args(["stash", "pop"]);
    if restore_index {
        out.push("--index".into());
    }
    out.push(stash_ref(index).into());
    out
}

pub fn stash_drop_args(index: i64) -> Args {
    with(["stash", "drop"], &[&stash_ref(index)])
}

/// A raw object name would apply but never drop, so this addresses by position.
pub fn stash_branch_args(name: &str, index: i64) -> Args {
    with(["stash", "branch"], &[name, &stash_ref(index)])
}

pub fn stash_rev_parse_args(index: i64) -> Args {
    with(["rev-parse"], &[&stash_ref(index)])
}

pub fn remotes_args() -> Args {
    args(["remote"])
}

/// The checked-out ref, `HEAD` when detached.
pub fn head_ref_args() -> Args {
    args(["rev-parse", "--symbolic-full-name", "HEAD"])
}

/// Exit 128 means no such remote.
pub fn remote_get_url_args(name: &str) -> Args {
    with(["remote", "get-url"], &[name])
}

/// Exit 1 means no such tracking ref.
pub fn remote_tip_args(remote: &str, branch: &str) -> Args {
    let mut out = args(["rev-parse", "-q", "--verify"]);
    out.push(format!("refs/remotes/{remote}/{branch}").into());
    out
}

/// Exit 128 when `upstream` does not resolve.
pub fn ahead_behind_args(branch: &str, upstream: &str) -> Args {
    let mut out = args(["rev-list", "--left-right", "--count"]);
    out.push(format!("{branch}...{upstream}").into());
    out
}

/// The pull and rebase keys. The branch name is quoted: `a(b` would make git exit 6.
pub fn pull_config_args(branch: &str) -> Args {
    let mut out = args(["config", "--null", "--get-regexp"]);
    let branch = regex::escape(branch);
    out.push(format!(r"^(pull\.(rebase|ff)|branch\.{branch}\.rebase)$").into());
    out
}

/// Exit 1 (unset) is the common case.
pub fn core_ask_pass_args() -> Args {
    args(["config", "--get", "core.askPass"])
}

/// Exit 0 for a fast forward, 1 for a forced move.
pub fn is_ancestor_args(a: &str, b: &str) -> Args {
    with(["merge-base", "--is-ancestor"], &[a, b])
}

pub fn check_ref_format_branch_args(name: &str) -> Args {
    with(["check-ref-format", "--branch"], &[name])
}
