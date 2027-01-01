//! Left-right counts, merge predictions, branch inventory and worktree lists.

use kira_git_porcelain::inventory::{InventoryRef, parse_inventory};
use kira_git_porcelain::left_right::parse_left_right_count;
use kira_git_porcelain::merge_tree::*;
use kira_git_porcelain::worktree::parse_worktree_list;

use crate::fixture;

#[test]
fn parse_left_right_count_counts() {
    assert_eq!(parse_left_right_count(b"3\t5\n").unwrap(), (3, 5));
}

#[test]
fn parse_left_right_count_zero() {
    assert_eq!(parse_left_right_count(b"0\t0").unwrap(), (0, 0));
}

#[test]
fn parse_left_right_count_garbage() {
    for bad in [&b"not a count"[..], b"3", b"x\ty"] {
        assert!(parse_left_right_count(bad).is_err());
    }
}

#[test]
fn merge_tree_args_with_and_without_a_base() {
    let head = [
        "merge-tree",
        "--write-tree",
        "--messages",
        "--name-only",
        "-z",
    ];
    assert_eq!(
        merge_tree_args("HEAD", "topic", None),
        [&head[..], &["HEAD", "topic"]].concat()
    );
    assert_eq!(
        merge_tree_args("HEAD", "c^1", Some("c")),
        [&head[..], &["--merge-base=c", "HEAD", "c^1"]].concat()
    );
}

#[test]
fn parse_merge_tree_output_clean() {
    let prediction = parse_merge_tree_output(&fixture("mergeTree/clean.bin"), 0).unwrap();
    assert!(
        matches!(prediction, MergePrediction::Clean { ref tree_id, .. } if !tree_id.is_empty())
    );
}

fn conflicts(path: &str) -> (Vec<bstr::BString>, Vec<String>) {
    match parse_merge_tree_output(&fixture(path), 1).unwrap() {
        MergePrediction::Conflicts { paths, messages } => (paths, messages),
        other => panic!("{other:?}, want conflicts"),
    }
}

#[test]
fn parse_merge_tree_output_conflicts() {
    let (paths, messages) = conflicts("mergeTree/conflict.bin");
    assert_eq!(paths, ["f.txt"]);
    assert!(!messages.is_empty());
}

#[test]
fn parse_merge_tree_output_conflict_path_with_quote_character() {
    let (paths, messages) = conflicts("mergeTree/conflictQuotedPath.bin");
    assert_eq!(paths, ["f\".txt"]);
    assert!(!messages.is_empty());
}

#[test]
fn parse_merge_tree_output_real_failure_is_an_error() {
    assert!(parse_merge_tree_output(b"fatal: bad revision", 128).is_err());
}

fn line(fields: [&str; 8]) -> Vec<u8> {
    let mut out = fields.join("\0").into_bytes();
    out.extend_from_slice(b"\0\n");
    out
}

#[test]
fn parse_inventory_rows() {
    let (ada, mail) = ("Ada Lovelace", "ada@example.com");
    let raw = [
        line([
            "refs/heads/main",
            "aaa111",
            "1700000000",
            ada,
            mail,
            "/home/dev/repo",
            "refs/remotes/origin/main",
            "[ahead 2, behind 3]",
        ]),
        line([
            "refs/heads/gonebranch",
            "bbb222",
            "1700000100",
            ada,
            mail,
            "",
            "refs/remotes/origin/gonebranch",
            "[gone]",
        ]),
        line([
            "refs/heads/feature",
            "ccc333",
            "1700000200",
            ada,
            mail,
            "",
            "",
            "",
        ]),
        line([
            "refs/remotes/origin/review-branch",
            "ddd444",
            "1700000300",
            "Grace Hopper",
            "grace@example.com",
            "",
            "",
            "",
        ]),
    ]
    .concat();
    let rows = parse_inventory(&raw).unwrap();
    assert_eq!(rows.len(), 4);
    let short = |name: &str| -> &InventoryRef { rows.iter().find(|r| r.short == name).unwrap() };
    let track = |r: &InventoryRef| (r.upstream_ahead, r.upstream_behind, r.upstream_gone);

    let main = short("main");
    assert_eq!((&*main.refname, &*main.remote), ("refs/heads/main", ""));
    assert_eq!(track(main), (2, 3, false));
    assert_eq!(main.worktree_path, "/home/dev/repo");
    assert_eq!(main.author_email, mail);
    assert_eq!(track(short("gonebranch")), (0, 0, true));
    let feature = short("feature");
    assert_eq!((&*feature.upstream, track(feature)), ("", (0, 0, false)));
    assert!(feature.worktree_path.is_empty());
    let review = short("review-branch");
    assert_eq!(review.refname, "refs/remotes/origin/review-branch");
    assert_eq!(review.remote, "origin");
    assert_eq!(review.author_name, "Grace Hopper");
}

#[test]
fn parse_inventory_empty() {
    assert!(parse_inventory(b"").unwrap().is_empty());
}

#[test]
fn parse_inventory_wrong_field_count() {
    assert!(parse_inventory(b"refs/heads/main\0aaa111\n").is_err());
}

#[test]
fn parse_inventory_worktree_path_with_newline() {
    let raw = [
        line([
            "refs/heads/wt",
            "aaa111",
            "1",
            "A",
            "a@x",
            "/tmp/w\nx",
            "",
            "",
        ]),
        line(["refs/heads/main", "bbb222", "2", "A", "a@x", "", "", ""]),
    ]
    .concat();
    let rows = parse_inventory(&raw).unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].worktree_path, "/tmp/w\nx");
    assert_eq!(rows[1].short, "main");
}

/// `worktree list --porcelain -z` framing: each part ends in NUL.
fn nul(parts: &[&str]) -> Vec<u8> {
    parts
        .iter()
        .flat_map(|p| [p.as_bytes(), b"\0"].concat())
        .collect()
}

const MAIN: [&str; 3] = [
    "worktree /repo",
    "HEAD aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
    "branch refs/heads/main",
];
const HEAD_B: &str = "HEAD bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

#[test]
fn parse_worktree_list_golden() {
    let raw = nul(&[
        MAIN[0],
        MAIN[1],
        MAIN[2],
        "",
        "worktree /repo-wt",
        HEAD_B,
        "branch refs/heads/feature",
        "",
    ]);
    let records = parse_worktree_list(&raw);
    assert_eq!(records.len(), 2);
    assert_eq!(records[0].path, "/repo");
    assert_eq!(records[0].head, "a".repeat(40));
    assert_eq!(records[0].branch, "refs/heads/main");
    assert_eq!(records[1].path, "/repo-wt");
    assert_eq!(records[1].branch, "refs/heads/feature");
    assert!(
        records
            .iter()
            .all(|r| !(r.locked || r.prunable || r.bare || r.detached))
    );
}

#[test]
fn parse_worktree_list_locked_and_prunable() {
    let raw = nul(&[
        MAIN[0],
        MAIN[1],
        MAIN[2],
        "",
        "worktree /repo-locked",
        HEAD_B,
        "branch refs/heads/m5branch",
        "locked testing lock reason",
        "",
        "worktree /repo-prunable",
        HEAD_B,
        "branch refs/heads/m7branch",
        "prunable gitdir file points to non-existent location",
        "",
    ]);
    let records = parse_worktree_list(&raw);
    assert_eq!(records.len(), 3);
    assert!(records[1].locked);
    assert_eq!(records[1].locked_reason, "testing lock reason");
    assert!(records[2].prunable);
    assert_eq!(
        records[2].prunable_reason,
        "gitdir file points to non-existent location"
    );
}

#[test]
fn parse_worktree_list_detached_and_bare() {
    let raw = nul(&[
        "worktree /repo.git",
        "bare",
        "",
        "worktree /repo-detached",
        MAIN[1],
        "detached",
        "",
    ]);
    let records = parse_worktree_list(&raw);
    assert_eq!(records.len(), 2);
    assert!(records[0].bare && records[0].branch.is_empty());
    assert!(records[1].detached && records[1].branch.is_empty());
}

#[test]
fn parse_worktree_list_newline_in_path() {
    let raw = nul(&["worktree /repo/weird\npath", MAIN[1], MAIN[2], ""]);
    let records = parse_worktree_list(&raw);
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].path, "/repo/weird\npath");
}

#[test]
fn parse_worktree_list_unknown_attribute_ignored() {
    let raw = nul(&[
        MAIN[0],
        MAIN[1],
        MAIN[2],
        "some-future-attribute value nobody expects yet",
        "",
    ]);
    let records = parse_worktree_list(&raw);
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].path, "/repo");
    assert_eq!(records[0].branch, "refs/heads/main");
}

#[test]
fn parse_worktree_list_truncated_input() {
    assert!(parse_worktree_list(b"").is_empty());
    for raw in [nul(&[MAIN[0], MAIN[1], MAIN[2], ""]), nul(&MAIN)] {
        let records = parse_worktree_list(&raw);
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].path, "/repo");
    }
}

#[test]
fn parse_worktree_list_path_composes_to_nfc() {
    let raw = nul(&["worktree /repo/cafe\u{301}", MAIN[1], MAIN[2], ""]);
    let records = parse_worktree_list(&raw);
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].path, "/repo/caf\u{e9}");
}
