//! Parsers against the golden git output, argument lists against the reference's table.

#[cfg(test)]
mod args;
#[cfg(test)]
mod blame;
#[cfg(test)]
mod diff;
#[cfg(test)]
mod diff_tree;
#[cfg(test)]
mod live;
#[cfg(test)]
mod log;
#[cfg(test)]
mod op_args;
#[cfg(test)]
mod ops;
#[cfg(test)]
mod refs;
#[cfg(test)]
mod rows;
#[cfg(test)]
mod show;
#[cfg(test)]
mod stash;
#[cfg(test)]
mod status;

#[cfg(test)]
use kira_git_porcelain::records::RecordSplitter;

#[cfg(test)]
pub fn fixture(path: &str) -> Vec<u8> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata");
    std::fs::read(dir.join(path)).unwrap()
}

/// A fixture's NUL-terminated records.
#[cfg(test)]
pub fn records(path: &str) -> Vec<Vec<u8>> {
    let mut splitter = RecordSplitter::new(0);
    let records = splitter.push(&fixture(path)).unwrap();
    assert_eq!(splitter.flush(), None, "{path}: unterminated bytes");
    records
}
