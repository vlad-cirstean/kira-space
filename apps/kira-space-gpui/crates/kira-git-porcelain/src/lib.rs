//! Git's command lines and output formats: argument lists, parsers and the commit store. No
//! process, no file access.

#![forbid(unsafe_code)]

use std::ffi::OsString;

pub mod blame;
pub mod branch_list;
pub mod containment;
pub mod diff;
pub mod diff_tree;
pub mod inventory;
pub mod left_right;
pub mod log;
pub mod ls_tree;
pub mod merge_tree;
pub mod op_error;
pub mod ops;
pub mod path;
pub mod progress;
pub mod push;
pub mod records;
pub mod ref_snapshot;
pub mod reflog;
pub mod refs;
pub mod remote;
pub mod review;
pub mod show;
pub mod stash;
pub mod status;
pub mod store;
pub mod working_diff;
pub mod worktree;

/// Arguments of one git command, after the ones every command gets. Paths keep their bytes.
pub type Args = Vec<OsString>;

pub(crate) fn args<const N: usize>(list: [&str; N]) -> Args {
    list.into_iter().map(OsString::from).collect()
}

pub(crate) fn path_arg(path: &[u8]) -> OsString {
    use std::os::unix::ffi::OsStringExt as _;
    OsString::from_vec(path.to_vec())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// An unterminated record grew past the cap.
    RecordTooLarge,
    /// Output that git's format does not allow.
    Invalid(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::RecordTooLarge => {
                f.write_str("porcelain: an unterminated record exceeded the remainder cap")
            }
            Self::Invalid(text) => f.write_str(text),
        }
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;

macro_rules! invalid {
    ($($arg:tt)*) => {
        $crate::Error::Invalid(format!($($arg)*))
    };
}
pub(crate) use invalid;
