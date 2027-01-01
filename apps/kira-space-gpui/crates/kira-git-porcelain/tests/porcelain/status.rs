use kira_git_porcelain::diff::worktree_diff_args;
use kira_git_porcelain::status::*;
use kira_git_porcelain::working_diff::working_name_status_args;

use crate::records;

fn parsed(path: &str) -> StatusResult {
    parse_status(&records(path)).unwrap()
}

fn one(path: &str) -> StatusEntry {
    let mut result = parsed(path);
    assert_eq!(result.entries.len(), 1, "{path}");
    result.entries.remove(0)
}

#[test]
fn parse_status_clean() {
    let result = parsed("status/clean.bin");
    assert!(!result.branch.unborn && !result.branch.oid.is_empty());
    assert!(!result.branch.detached);
    assert_eq!(result.branch.head_name, "main");
    assert!(result.entries.is_empty());
}

#[test]
fn parse_status_mixed() {
    let result = parsed("status/mixed.bin");
    assert_eq!(result.branch.ahead_behind, None);
    let mut rows: Vec<_> = result
        .entries
        .iter()
        .map(|e| (e.path.to_string(), e.kind, e.staged, e.unstaged))
        .collect();
    rows.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(
        rows,
        [
            ("a.txt".into(), EntryKind::Ordinary, b'.', b'M'),
            ("staged.txt".into(), EntryKind::Ordinary, b'A', b'.'),
            ("untracked.txt".into(), EntryKind::Untracked, b'.', b'.'),
        ]
    );
}

#[test]
fn parse_status_renamed() {
    let entry = one("status/renamed.bin");
    assert_eq!(entry.kind, EntryKind::Renamed);
    assert_eq!(entry.path, "renamed.txt");
    assert_eq!(entry.original_path, "old.txt");
    assert!(!entry.copy);
    assert_eq!((entry.similarity, entry.staged), (100, b'R'));
}

#[test]
fn parse_status_unmerged() {
    let entry = one("status/unmerged.bin");
    assert_eq!(entry.kind, EntryKind::Unmerged);
    assert_eq!(entry.path, "f.txt");
    assert_eq!((entry.staged, entry.unstaged), (b'U', b'U'));
}

#[test]
fn parse_status_unborn() {
    let result = parsed("status/unborn.bin");
    assert!(result.branch.unborn && result.branch.oid.is_empty());
    assert_eq!(result.branch.head_name, "main");
    assert!(result.entries.is_empty());
}

#[test]
fn parse_status_path_with_space() {
    let record = "1 .M N... 100644 100644 100644 78981922613b2afb6025042ff6bd878ac1994e8 \
                  78981922613b2afb6025042ff6bd878ac1994e8 a file with spaces.txt";
    let result = parse_status(&[record]).unwrap();
    assert_eq!(result.entries.len(), 1);
    assert_eq!(result.entries[0].path, "a file with spaces.txt");
}

#[test]
fn parse_status_unrecognised_marker() {
    assert!(parse_status(&["x bogus record"]).is_err());
}

#[test]
fn parse_status_untracked_path_stays_decomposed() {
    let result = parse_status(&["? cafe\u{301}.txt"]).unwrap();
    assert_eq!(result.entries.len(), 1);
    assert_eq!(result.entries[0].path, "cafe\u{301}.txt");
}

#[test]
fn parse_status_renamed_missing_original_path_chunk() {
    let record = "2 R. N... 100644 100644 100644 0c2aa38e0600e0d2df09c2f84664d8a14f899879 \
                  0c2aa38e0600e0d2df09c2f84664d8a14f899879 R100 renamed.txt";
    assert!(parse_status(&[record]).is_err());
}

#[test]
fn a_status_path_that_is_no_utf8_keeps_its_bytes() {
    let result = parse_status(&[&b"? caf\xe9"[..]]).unwrap();
    assert_eq!(result.entries[0].path, &b"caf\xe9"[..]);
}

#[test]
fn working_tree_reads_ignore_submodules() {
    for args in [
        status_args(),
        working_name_status_args("HEAD"),
        worktree_diff_args("HEAD", b"a"),
    ] {
        assert!(
            args.iter().any(|a| a == "--ignore-submodules=all"),
            "{args:?}"
        );
    }
}
