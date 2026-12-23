//! The ADE board, plan, links and sessions.

use kira_core::slices::Slice;

pub struct AdeSlice;

impl Slice for AdeSlice {
    fn name(&self) -> &'static str {
        "ade"
    }
}
