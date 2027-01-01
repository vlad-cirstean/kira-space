use std::collections::BTreeMap;

use kira_git_porcelain::stash::*;
use kira_wire::porcelain::StashEntry;

use crate::fixture;

fn stashes(path: &str) -> Vec<StashEntry> {
    parse_stash_list(&fixture(path), &BTreeMap::new()).unwrap()
}

#[test]
fn stash_list_args_ask_for_numstat() {
    let format = format!("--format={STASH_FORMAT}");
    assert_eq!(
        stash_list_args(),
        ["stash", "list", "-z", "--numstat", "-M", "-C", &format]
    );
}

#[test]
fn stash_untracked_ls_tree_args_list_names() {
    assert_eq!(
        stash_untracked_ls_tree_args("abc123"),
        ["ls-tree", "-r", "--name-only", "-z", "abc123"]
    );
}

#[test]
fn parse_stash_list_two_entry() {
    let subjects = parse_stash_base_subjects(&fixture("stash/twoEntry.subjects.bin")).unwrap();
    let entries = parse_stash_list(&fixture("stash/twoEntry.list.bin"), &subjects).unwrap();
    assert_eq!(entries.len(), 2);
    let (top, bottom) = (&entries[0], &entries[1]);
    assert_eq!(top.index, 0);
    assert_eq!(top.message, "On main: second stash");
    assert_eq!(top.branch.as_deref(), Some("main"));
    assert_eq!(top.file_count, 1);
    assert_eq!(top.untracked_sha, None);
    assert!(!top.included_untracked);
    assert!(!top.index_sha.is_empty());
    assert_eq!(top.base_subject, "second commit");
    assert_eq!(bottom.index, 1);
    assert_eq!(bottom.message, "On main: first stash");
    assert!(bottom.untracked_sha.is_some() && bottom.included_untracked);
    assert_eq!(bottom.file_count, 1);
    assert_eq!(top.base_sha, bottom.base_sha);
    assert_eq!(bottom.base_subject, "second commit");
}

#[test]
fn parse_stash_list_store_restored() {
    let entries = stashes("stash/storeRestored.bin");
    assert_eq!(entries.len(), 1);
    assert_eq!(
        entries[0].message,
        "custom restore message, no WIP/On prefix"
    );
    assert_eq!(entries[0].branch, None);
    assert_eq!(entries[0].base_subject, "");
}

#[test]
fn parse_stash_list_detached() {
    let entries = stashes("stash/detached.bin");
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].message, "On (no branch): detached test");
    assert_eq!(entries[0].branch, None);
}

#[test]
fn parse_stash_list_malformed_header() {
    assert!(parse_stash_list(b"not-a-header\0", &BTreeMap::new()).is_err());
}

#[test]
fn parse_stash_list_rename_path_never_misdetected_as_header() {
    let (first, second, base) = ("a".repeat(40), "e".repeat(40), "b".repeat(40));
    let raw = format!(
        "stash@{{0}}\x1f{first}\x1f{base}\x1f1690000000\x1fOn main: rename\0\
         \n1\t1\t\0old.txt\0stash@{{0}}\0\
         stash@{{1}}\x1f{second}\x1f{base}\x1f1690000001\x1fOn main: two\0"
    );
    let entries = parse_stash_list(raw.as_bytes(), &BTreeMap::new()).unwrap();
    assert_eq!(entries.len(), 2);
    assert_eq!((&entries[0].sha, entries[0].file_count), (&first, 1));
    assert_eq!((&entries[1].sha, entries[1].index), (&second, 1));
}

#[test]
fn a_stash_with_a_path_that_is_no_utf8_counts_it() {
    let mut raw = format!(
        "stash@{{0}}\x1f{}\x1f{}\x1f1\x1fOn main: x\0\n1\t0\t",
        "a".repeat(40),
        "b".repeat(40)
    )
    .into_bytes();
    raw.extend_from_slice(b"caf\xe9\0");
    assert_eq!(
        parse_stash_list(&raw, &BTreeMap::new()).unwrap()[0].file_count,
        1
    );
}
