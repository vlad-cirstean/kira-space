//! Repositories: the commit graph and git state views.

// Declared ahead of their first use: Cargo denies an unused dependency.
use async_channel as _;
use gpui as _;
use gpui_component as _;
use kira_git_state as _;
use kira_graph as _;
use kira_i18n as _;
use kira_query as _;
use kira_ui as _;
use kira_wire as _;
use serde as _;
use serde_json as _;

use kira_core::slices::Slice;

pub struct GitSlice;

impl Slice for GitSlice {
    fn name(&self) -> &'static str {
        "git"
    }
}
