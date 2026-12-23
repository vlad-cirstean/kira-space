//! Repositories: the commit graph and git state views.

use kira_core::slices::Slice;

pub struct GitSlice;

impl Slice for GitSlice {
    fn name(&self) -> &'static str {
        "git"
    }
}
