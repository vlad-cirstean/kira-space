//! Rooted file access, the file lock, file watching and file types. Plain blocking code.

#![forbid(unsafe_code)]

mod error;
pub mod filetypes;
pub mod lock;
mod service;
pub mod watch;

pub use error::{FileError, Kind};
pub use service::{
    Entry, FileKind, Flow, Info, Pending, Perm, Policy, RenameOptions, Service, Symlinks, TempDir,
    TempFile, Version, WalkOptions, WriteOptions, valid_name,
};
/// The open file [`Service::open`] and [`Service::append`] give.
pub use std::fs::File;
