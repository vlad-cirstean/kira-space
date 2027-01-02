//! What a person has reviewed of a branch: marks, comments and the lines that left, kept in
//! `review.db` and moved across commits.

#![forbid(unsafe_code)]

mod anchor;
pub mod base;
mod comments;
mod content;
mod db;
mod delta;
mod diff;
mod entry;
mod error;
pub mod export;
mod files;
mod marks;
pub mod project;
mod promote;
pub mod ranges;
mod records;
mod removed;
pub mod snapshot;
mod sql;
mod store;
mod working;

pub use comments::Draft;
pub use diff::DiffMode;
pub use entry::{GitReviews, RepoReview};
pub use error::ReviewError;
pub use records::{
    Author, Comment, CommentKind, CommentState, ContentKind, FileRecord, Origin, Put, RemovedBlock,
    RemovedSource, Reply, ReviewState, Sent, WorkingRecord,
};
pub use store::{IDLE_TTL, MAX_COMMENT_BYTES, Store, normalize_body};
pub use working::{WorkingReview, WorkingStates, working_stamp};
