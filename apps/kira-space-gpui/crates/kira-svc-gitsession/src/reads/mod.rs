//! The reads a window shows. Refs, status, stashes and worktrees are in their own modules.

mod blob;
mod detail;
mod diff;
mod working;

pub use diff::{MAX_PATCH_BYTES, PatchBody};

use kira_wire::codes;

use crate::error::GitError;

fn bad_request(message: &str) -> GitError {
    GitError::new(codes::BAD_REQUEST, message)
}
