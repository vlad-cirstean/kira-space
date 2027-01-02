//! The arguments of every operation and push, against a table the reference made once.

use std::ffi::OsStr;

use kira_git_porcelain::Args;
use kira_git_porcelain::ops::*;
use kira_git_porcelain::push::{delete_remote_branch_args, force_push_args, push_args};

fn cases() -> Vec<(String, Args)> {
    let path = OsStr::new("/w");
    let mut out: Vec<(String, Args)> = Vec::new();
    let mut row = |name: &str, args: Args| out.push((name.to_owned(), args));
    row("branch_create", branch_create_args("b", "s"));
    row(
        "fast_forward_ref",
        fast_forward_ref_args("refs/heads/b", "new", "old"),
    );
    row(
        "branch_create_and_switch",
        branch_create_and_switch_args("b", "s"),
    );
    row("branch_set_upstream", branch_set_upstream_args("b", "o/b"));
    row("branch_unset_upstream", branch_unset_upstream_args("b"));
    row("branch_rename", branch_rename_args("a", "b"));
    row("detach_head", detach_head_args());
    row("rewritten_paths", rewritten_paths_args("t"));
    row("fetch_refspec", fetch_refspec_args("o", "b", false));
    row("fetch_refspec prune", fetch_refspec_args("o", "b", true));
    row("fetch_refspecs", fetch_refspecs_args("o", &["a:b", "c:d"]));
    row("merge_ff_only", merge_ff_only_args("o/b"));
    row("merge", merge_args("o/b"));
    row("delete_remote_branch", delete_remote_branch_args("o", "b"));
    row("remotes", remotes_args());
    row("head_ref", head_ref_args());
    row("remote_get_url", remote_get_url_args("o"));
    row("remote_tip", remote_tip_args("o", "b"));
    row("ahead_behind", ahead_behind_args("b", "o/b"));
    row("pull_config", pull_config_args("a.b"));
    row("core_ask_pass", core_ask_pass_args());
    row("is_ancestor", is_ancestor_args("a", "b"));
    row("check_ref_format_branch", check_ref_format_branch_args("b"));
    row("stash_branch", stash_branch_args("b", 2));
    row("stash_drop", stash_drop_args(2));
    row("stash_rev_parse", stash_rev_parse_args(2));
    row("tag_delete", tag_delete_args("v"));
    row("tag_create", tag_create_args("v", "t", None, false));
    row(
        "tag_create message force",
        tag_create_args("v", "t", Some("msg"), true),
    );
    row(
        "stash_push",
        stash_push_args::<&OsStr>(None, false, false, &[]),
    );
    row(
        "stash_push all",
        stash_push_args(Some("msg"), true, true, &["p"]),
    );
    row(
        "worktree_add_existing_branch",
        worktree_add_existing_branch_args(path, "b"),
    );
    row(
        "worktree_add_new_branch",
        worktree_add_new_branch_args(path, "b", "s"),
    );
    row("worktree_add_detach", worktree_add_detach_args(path, "c"));
    for f in [false, true] {
        row(&format!("branch_delete {f}"), branch_delete_args("b", f));
        row(&format!("switch {f}"), switch_args("b", f));
        row(&format!("switch_detach {f}"), switch_detach_args("t", f));
        row(
            &format!("switch_create_tracking {f}"),
            switch_create_tracking_args("b", "o/b", f),
        );
        row(&format!("rebase {f}"), rebase_args("o/b", f));
        row(&format!("push {f}"), push_args("o", "a", "b", f));
        row(
            &format!("force_push {f}"),
            force_push_args("o", "a", "b", f),
        );
        row(&format!("stash_apply {f}"), stash_apply_args("sha", f));
        row(&format!("stash_pop {f}"), stash_pop_args(2, f));
        row(
            &format!("worktree_remove {f}"),
            worktree_remove_args(path, f),
        );
        for g in [false, true] {
            row(&format!("fetch {f} {g}"), fetch_args("o", f, g));
        }
    }
    row("switch_track", switch_track_args("b", "o/b"));
    out
}

#[test]
fn arguments_match_the_reference_table() {
    let table: Vec<&str> = include_str!("../../testdata/op-args.tsv").lines().collect();
    let made: Vec<String> = cases()
        .into_iter()
        .map(|(name, args)| {
            let args: Vec<_> = args.iter().map(|arg| arg.to_string_lossy()).collect();
            format!("{name}\t{}", args.join("\t"))
        })
        .collect();
    assert_eq!(made, table);
}
