//! Docker and automations.

// Declared ahead of their first use: Cargo denies an unused dependency.
use async_channel as _;
use gpui as _;
use gpui_component as _;
use kira_editor as _;
use kira_query as _;
use kira_studio as _;
use kira_terminal as _;
use serde as _;
use serde_json as _;

pub(crate) use kira_core::behaviour::query::matches_query;
use kira_core::slices::Slice;

pub mod automations;
pub mod docker;

pub struct OpsSlice;

impl Slice for OpsSlice {
    fn name(&self) -> &'static str {
        "ops"
    }
}
