//! What a person has reviewed of a branch: marks, comments and the lines that left, kept in
//! `review.db` and moved across commits.

#![forbid(unsafe_code)]

mod db;
mod error;
pub mod export;
pub mod project;
pub mod ranges;
mod records;
pub mod snapshot;
mod sql;
mod store;

pub use error::ReviewError;
pub use records::{
    Author, Comment, CommentKind, CommentState, ContentKind, FileRecord, Origin, Put, RemovedBlock,
    RemovedSource, Reply, ReviewState, Sent, WorkingRecord,
};
pub use store::{IDLE_TTL, MAX_COMMENT_BYTES, Store, normalize_body};
