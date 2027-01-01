use std::collections::BTreeMap;

use kira_git_porcelain::diff_tree::*;
use kira_wire::porcelain::FileChangeKind;

use crate::records;

fn name_status(path: &str) -> Vec<FileChange> {
    parse_name_status_records(&records(path)).unwrap()
}

fn change(
    kind: FileChangeKind,
    path: &str,
    original: Option<&str>,
) -> (FileChangeKind, String, Option<String>) {
    (kind, path.into(), original.map(Into::into))
}

fn seen(c: &FileChange) -> (FileChangeKind, String, Option<String>) {
    let wire = c.wire();
    (wire.kind, wire.path, wire.original_path)
}

#[test]
fn parse_numstat_records_rename_with_edit() {
    let entries = parse_numstat_records(&records("diffTree/renameWithEdit.numstat.bin")).unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].path, "new.txt");
    assert_eq!(entries[0].original_path, Some("old.txt".into()));
}

#[test]
fn parse_numstat_records_counts() {
    let got = parse_numstat_records(&[
        "3\t0\ta.txt",
        "-\t-\timg.png",
        "2\t5\t",
        "old.txt",
        "new.txt",
    ])
    .unwrap();
    let entry = |path: &str, original: Option<&str>, added, deleted, binary| NumstatEntry {
        path: path.into(),
        original_path: original.map(Into::into),
        added,
        deleted,
        binary,
    };
    assert_eq!(
        got,
        [
            entry("a.txt", None, 3, 0, false),
            entry("img.png", None, 0, 0, true),
            entry("new.txt", Some("old.txt"), 2, 5, false),
        ]
    );
}

#[test]
fn parse_name_status_records_rename_with_edit() {
    let entries = name_status("diffTree/renameWithEdit.nameStatus.bin");
    assert_eq!(entries.len(), 1);
    assert_eq!(
        seen(&entries[0]),
        change(FileChangeKind::RENAMED, "new.txt", Some("old.txt"))
    );
    assert_eq!(entries[0].similarity, Some(85));
}

#[test]
fn parse_name_status_records_mixed() {
    let by_path: BTreeMap<String, FileChange> = name_status("diffTree/mixed.nameStatus.bin")
        .into_iter()
        .map(|c| (c.wire().path, c))
        .collect();
    for (path, kind) in [
        ("added.txt", FileChangeKind::ADDED),
        ("bin.dat", FileChangeKind::MODIFIED),
        ("copyDst.txt", FileChangeKind::COPIED),
        ("copySrc.txt", FileChangeKind::MODIFIED),
        ("deleted.txt", FileChangeKind::DELETED),
        ("modified.txt", FileChangeKind::MODIFIED),
        ("typechange.txt", FileChangeKind::TYPE_CHANGED),
    ] {
        assert_eq!(by_path[path].kind, kind, "{path}");
    }
    let copy = &by_path["copyDst.txt"];
    assert_eq!(copy.original_path, Some("copySrc.txt".into()));
    assert_eq!(copy.similarity, Some(100));
    let added = &by_path["added.txt"];
    assert_eq!(
        (added.similarity, added.original_path.as_ref()),
        (None, None)
    );
}

#[test]
fn parse_numstat_records_truncated_rename() {
    assert!(parse_numstat_records(&["1\t1\t", "old.txt"]).is_err());
}

#[test]
fn parse_name_status_records_unknown_letter() {
    assert!(parse_name_status_records(&["Z", "some.txt"]).is_err());
}

#[test]
fn parse_numstat_records_path_stays_decomposed() {
    let entries = parse_numstat_records(&["1\t1\tcafe\u{301}.txt"]).unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].path, "cafe\u{301}.txt");
}

#[test]
fn parse_name_status_records_path_stays_decomposed() {
    let entries = parse_name_status_records(&["M", "cafe\u{301}.txt"]).unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].path, "cafe\u{301}.txt");
}

#[test]
fn a_path_that_is_no_utf8_keeps_its_bytes_and_marks_each_one_on_the_wire() {
    let entries = parse_name_status_records(&[&b"M"[..], b"a\xe2\x82.txt"]).unwrap();
    assert_eq!(entries[0].path, &b"a\xe2\x82.txt"[..]);
    assert_eq!(entries[0].wire().path, "a\u{fffd}\u{fffd}.txt");
}

#[test]
fn parse_working_diff_mixed() {
    let combined = name_status("workingDiff/mixed.nameStatus.bin");
    assert_eq!(
        combined.iter().map(seen).collect::<Vec<_>>(),
        [
            change(FileChangeKind::MODIFIED, "a.txt", None),
            change(FileChangeKind::ADDED, "staged.txt", None),
        ]
    );
}

#[test]
fn parse_working_diff_unstaged_rename() {
    let combined = name_status("workingDiff/renamed.nameStatus.bin");
    assert_eq!(
        combined.iter().map(seen).collect::<Vec<_>>(),
        [change(
            FileChangeKind::RENAMED,
            "renamed.txt",
            Some("old.txt")
        )]
    );
}

#[test]
fn parse_working_diff_unborn_head() {
    let combined = name_status("workingDiff/unbornHead.nameStatus.bin");
    assert_eq!(
        combined.iter().map(seen).collect::<Vec<_>>(),
        [change(FileChangeKind::ADDED, "staged.txt", None)]
    );
}
