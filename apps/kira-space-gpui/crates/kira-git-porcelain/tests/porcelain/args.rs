use std::collections::BTreeMap;
use std::path::Path;

use kira_git_porcelain::Args;
use kira_git_porcelain::log::{RangeSpec, Scope, WalkSpec};
use kira_git_porcelain::{
    blame, branch_list, containment, diff, diff_tree, inventory, log, merge_tree, ref_snapshot,
    reflog, refs, review, show, stash, status, working_diff, worktree,
};

use crate::fixture;

fn range(base: &str, branch: &str) -> WalkSpec {
    WalkSpec {
        range: Some(RangeSpec {
            base: base.into(),
            branch: branch.into(),
        }),
        ..WalkSpec::default()
    }
}

fn built() -> BTreeMap<&'static str, Args> {
    let spec = WalkSpec {
        exclude_stash: true,
        include_stash: true,
        stash_shas: vec!["s1".into(), "s2".into()],
        ..WalkSpec::default()
    };
    let head = WalkSpec {
        scope: Scope::Head,
        ..WalkSpec::default()
    };
    let from = Some("FROM");
    BTreeMap::from([
        ("logSession", log::log_session_args(&spec)),
        (
            "logSessionSkip",
            log::log_session_skip_args(&range("main", "topic"), 5000),
        ),
        ("logScan", log::log_scan_args(&head)),
        ("headsRefs", refs::heads_refs_args()),
        ("tagRefs", refs::tag_refs_args()),
        ("refSnapshot", ref_snapshot::ref_snapshot_args()),
        ("status", status::status_args()),
        (
            "fileDiff",
            diff::file_diff_args(from, "TO", b"new name", Some(b"old name")),
        ),
        (
            "fileDiffRoot",
            diff::file_diff_args(None, "TO", b"new name", None),
        ),
        ("worktreeDiff", diff::worktree_diff_args("HEAD", b"a b")),
        ("nameStatus", diff_tree::name_status_args(from, "TO")),
        ("nameStatusRoot", diff_tree::name_status_args(None, "TO")),
        (
            "rangeNameStatus",
            diff_tree::range_name_status_args(from, "TO"),
        ),
        ("rangeNumstat", diff_tree::range_numstat_args(from, "TO")),
        (
            "blameLine",
            blame::blame_line_args(Some("HEAD~1"), b"a b", 7),
        ),
        ("blameLineNoRev", blame::blame_line_args(None, b"a", 1)),
        ("branchList", branch_list::branch_list_args()),
        ("cherry", containment::cherry_args("up", "head", "lim")),
        ("threeDotDiff", containment::three_dot_diff_args("b", "t")),
        ("logPatch", containment::log_patch_args("ref", 20)),
        ("patchID", containment::patch_id_args()),
        ("inventory", inventory::inventory_args()),
        ("snapshot", inventory::snapshot_args()),
        (
            "mergeTree",
            merge_tree::merge_tree_args("HEAD", "topic", Some("base")),
        ),
        ("createdFrom", reflog::created_from_args("feature")),
        ("mergeBase", review::merge_base_args("a", "b")),
        ("countRange", review::count_range_args("a", "b")),
        ("isAncestor", review::is_ancestor_args("a", "b")),
        (
            "noIndexDiff",
            review::no_index_diff_args(Path::new("/tmp/a"), Path::new("/tmp/b")),
        ),
        ("originHead", review::origin_head_args()),
        ("showMetadata", show::show_metadata_args("sha")),
        (
            "showBodyAndSignature",
            show::show_body_and_signature_args("sha"),
        ),
        ("stashList", stash::stash_list_args()),
        (
            "stashBaseSubjects",
            stash::stash_base_subject_args(&["s1", "s2"]),
        ),
        (
            "stashUntrackedLsTree",
            stash::stash_untracked_ls_tree_args("sha"),
        ),
        ("emptyTreeHash", working_diff::empty_tree_hash_args()),
        (
            "workingNameStatus",
            working_diff::working_name_status_args("HEAD"),
        ),
        ("worktreeList", worktree::worktree_list_args()),
    ])
}

#[test]
fn argument_lists_are_the_reference_ones() {
    let want: BTreeMap<String, Vec<String>> =
        serde_json::from_slice(&fixture("args.json")).unwrap();
    let got: BTreeMap<String, Vec<String>> = built()
        .into_iter()
        .map(|(name, args)| {
            let args = args.into_iter().map(|a| a.into_string().unwrap()).collect();
            (name.to_owned(), args)
        })
        .collect();
    assert_eq!(got, want);
}
