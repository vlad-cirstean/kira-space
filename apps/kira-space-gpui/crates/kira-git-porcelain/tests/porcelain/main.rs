//! Parsers against the golden git output, argument lists against the reference's table.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod args;
mod blame;
mod diff;
mod diff_tree;
mod live;
mod log;
mod refs;
mod rows;
mod show;
mod stash;
mod status;

use kira_git_porcelain::records::RecordSplitter;

pub fn fixture(path: &str) -> Vec<u8> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata");
    std::fs::read(dir.join(path)).unwrap()
}

/// A fixture's NUL-terminated records.
pub fn records(path: &str) -> Vec<Vec<u8>> {
    let mut splitter = RecordSplitter::new(0);
    let records = splitter.push(&fixture(path)).unwrap();
    assert_eq!(splitter.flush(), None, "{path}: unterminated bytes");
    records
}
