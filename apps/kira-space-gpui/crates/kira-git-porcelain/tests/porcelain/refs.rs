use kira_git_porcelain::refs::parse_ref_rows;
use kira_wire::porcelain::RefRow;
use serde_json::{Value, json};

use crate::fixture;

fn named<'a>(rows: &'a [RefRow], refname: &str) -> &'a RefRow {
    rows.iter().find(|r| r.refname == refname).unwrap()
}

#[test]
fn parse_ref_rows_heads() {
    let rows = parse_ref_rows(&fixture("refs/heads.bin"), false).unwrap();
    assert_eq!(rows.len(), 4);
    let main = named(&rows, "refs/heads/main");
    assert_eq!((&*main.kind, &*main.short_name), ("branch", "main"));
    assert!(main.is_head);
    assert!(
        main.checked_out_in
            .as_deref()
            .is_some_and(|p| !p.is_empty())
    );
    assert_eq!(main.track, json!({ "ahead": 1, "behind": 0 }));
    assert_eq!(main.upstream.as_deref(), Some("refs/remotes/origin/main"));
    assert_eq!(named(&rows, "refs/heads/gonebranch").track, json!("gone"));
    let linked = named(&rows, "refs/heads/feature2");
    assert_eq!(linked.track, Value::Null);
    assert!(
        linked
            .checked_out_in
            .as_deref()
            .is_some_and(|p| p.ends_with("wt"))
    );
    assert_eq!(linked.annotation, None);
    let remote = named(&rows, "refs/remotes/origin/main");
    assert_eq!(
        (&*remote.kind, &*remote.short_name),
        ("remoteBranch", "origin/main")
    );
}

#[test]
fn parse_ref_rows_tags() {
    let rows = parse_ref_rows(&fixture("refs/tags.bin"), true).unwrap();
    assert_eq!(rows.len(), 2);
    let light = named(&rows, "refs/tags/v-light");
    assert_eq!((&*light.kind, &*light.short_name), ("tag", "v-light"));
    assert_eq!(light.annotation, None);
    assert_eq!(light.peeled_object_id, None);
    let annotated = named(&rows, "refs/tags/v-ann");
    let annotation = annotated.annotation.as_ref().unwrap();
    assert_eq!(annotation.tagger, "Kira Fixture");
    assert_eq!(annotation.subject, "Annotated subject");
    assert_eq!(annotation.body, "Body line one.\nBody line two.\n");
    let peeled = annotated.peeled_object_id.as_deref().unwrap();
    assert!(!peeled.is_empty() && peeled != annotated.object_id);
}

#[test]
fn parse_ref_rows_empty_input() {
    assert!(parse_ref_rows(b"", false).unwrap().is_empty());
    assert!(parse_ref_rows(b"", true).unwrap().is_empty());
}

#[test]
fn parse_ref_rows_nul_framing_malformed() {
    let raw = b"refs/tags/x\0sha\0commit\0\0\x000\0 \0\0\0\0\0subj\0body\0";
    assert!(parse_ref_rows(raw, true).is_err());
}

#[test]
fn parse_ref_rows_worktree_path_composes_to_nfc() {
    let record = format!(
        "refs/heads/main\0{}\0commit\0\0\x000\0*\0\0/repo/cafe\u{301}\0\0\0\n",
        "a".repeat(40)
    );
    let rows = parse_ref_rows(record.as_bytes(), false).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].checked_out_in.as_deref(), Some("/repo/caf\u{e9}"));
}

#[test]
fn parse_ref_rows_worktree_path_with_newline() {
    let record = format!(
        "refs/heads/wt\0{}\0commit\0\0\x000\0\0\0/tmp/w\nx\0\0\0\n\
         refs/heads/main\0{}\0commit\0\0\x000\0*\0\0\0\0\0\n",
        "a".repeat(40),
        "b".repeat(40)
    );
    let rows = parse_ref_rows(record.as_bytes(), false).unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].checked_out_in.as_deref(), Some("/tmp/w\nx"));
    assert_eq!(rows[1].refname, "refs/heads/main");
}
