//! The review layer of a diff: threads, comment marks and where they are written.

mod layer;
mod site;
mod source;
mod thread;

pub use layer::{Notice, ReviewLayer};
pub use site::{WindowReview, set_window_review, window_review};
pub use source::{
    CommittedSource, Concern, Draft, HunkStart, Loaded, ReviewSource, Reviewed, Write,
};
