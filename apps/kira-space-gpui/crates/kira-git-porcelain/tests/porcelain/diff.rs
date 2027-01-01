use kira_git_porcelain::diff::*;
use kira_wire::porcelain::{DiffHunk, DiffLineKind};

use crate::fixture;

fn parsed(path: &str) -> ParsedBody {
    parse_file_diff_body(&fixture(path)).unwrap()
}

fn hunks(path: &str) -> Vec<DiffHunk> {
    match parsed(path) {
        ParsedBody::Text(hunks) => hunks,
        other => panic!("{path}: {other:?}, want text"),
    }
}

fn kinds(hunk: &DiffHunk) -> Vec<DiffLineKind> {
    hunk.lines.iter().map(|l| l.kind.clone()).collect()
}

#[test]
fn parse_file_diff_body_text() {
    let hunks = hunks("diff/text.bin");
    assert_eq!(hunks.len(), 1);
    let hunk = &hunks[0];
    assert_eq!(
        (
            hunk.old_start,
            hunk.old_lines,
            hunk.new_start,
            hunk.new_lines
        ),
        (1, 3, 1, 3)
    );
    assert_eq!(
        kinds(hunk),
        [
            DiffLineKind::CONTEXT,
            DiffLineKind::DEL,
            DiffLineKind::ADD,
            DiffLineKind::CONTEXT
        ]
    );
    let (del, add) = (&hunk.lines[1], &hunk.lines[2]);
    assert_eq!(
        (&*del.text, del.old_line, del.new_line),
        ("line2", Some(2), None)
    );
    assert_eq!(
        (&*add.text, add.old_line, add.new_line),
        ("line2 CHANGED", None, Some(2))
    );
}

#[test]
fn parse_file_diff_body_rename() {
    let hunks = hunks("diff/rename.bin");
    assert_eq!(hunks.len(), 1);
    assert_eq!(hunks[0].old_start, 2);
}

#[test]
fn parse_file_diff_body_added_file() {
    let hunks = hunks("diff/addedFile.bin");
    assert_eq!(hunks.len(), 1);
    assert_eq!(hunks[0].old_lines, 0);
    assert_eq!(kinds(&hunks[0]), [DiffLineKind::ADD]);
}

#[test]
fn parse_file_diff_body_deleted_file() {
    let hunks = hunks("diff/deletedFile.bin");
    assert_eq!(hunks.len(), 1);
    assert_eq!(hunks[0].new_lines, 0);
}

#[test]
fn parse_file_diff_body_binary() {
    let ParsedBody::Binary { old_oid, new_oid } = parsed("diff/binary.bin") else {
        panic!("want binary");
    };
    assert!(!old_oid.is_empty() && !new_oid.is_empty());
}

#[test]
fn parse_file_diff_body_mode_only() {
    assert_eq!(
        parsed("diff/modeOnly.bin"),
        ParsedBody::Empty(EmptyReason::ModeChangeOnly)
    );
}

#[test]
fn parse_file_diff_body_pure_rename_is_identical() {
    let raw =
        b"diff --git a/a.txt b/b.txt\nsimilarity index 100%\nrename from a.txt\nrename to b.txt\n";
    assert_eq!(
        parse_file_diff_body(raw).unwrap(),
        ParsedBody::Empty(EmptyReason::Identical)
    );
}

#[test]
fn parse_file_diff_body_no_newline_at_eof() {
    let hunks = hunks("diff/noNewline.bin");
    assert_eq!(hunks.len(), 1);
    assert_eq!(hunks[0].lines.len(), 2);
    assert!(hunks[0].lines.iter().all(|l| l.no_newline_at_eof));
}

#[test]
fn parse_file_diff_body_blank_context_line_suppressed() {
    let hunks = hunks("diff/blankContextSuppressed.bin");
    assert_eq!(hunks.len(), 1);
    assert_eq!(
        kinds(&hunks[0]),
        [
            DiffLineKind::CONTEXT,
            DiffLineKind::ADD,
            DiffLineKind::CONTEXT,
            DiffLineKind::CONTEXT
        ]
    );
    assert_eq!(hunks[0].lines[2].text, "");
}

#[test]
fn parse_file_diff_body_lfs_pointer() {
    assert_eq!(
        parsed("diff/lfsPointer.bin"),
        ParsedBody::LfsPointer {
            oid: "sha256:5e44102a3521f3fea5053f4837c91589afba392a633f4c5e6ae825dc5609f706".into(),
            bytes: 12345,
        }
    );
}

#[test]
fn parse_file_diff_body_hunk_counts_disagree() {
    let raw = b"diff --git a/f.txt b/f.txt\nindex 111..222 100644\n--- a/f.txt\n+++ b/f.txt\n@@ -1,3 +1,3 @@\n line1\n-line2\n";
    assert!(parse_file_diff_body(raw).is_err());
}

#[test]
fn parse_file_diff_body_empty() {
    assert_eq!(
        parse_file_diff_body(b"").unwrap(),
        ParsedBody::Empty(EmptyReason::Identical)
    );
}

#[test]
fn has_deleted_post_image_cases() {
    assert!(has_deleted_post_image(&fixture("diff/deletedFile.bin")));
    assert!(!has_deleted_post_image(&fixture("diff/text.bin")));
    assert!(!has_deleted_post_image(b""));
}
