//! The ADE board, plan, links and sessions.

// Declared ahead of their first use: Cargo denies an unused dependency.
use gpui as _;
use gpui_component as _;
use kira_ade_state as _;
use kira_i18n as _;
use kira_query as _;
use kira_ui as _;
use kira_wire as _;
use serde_json as _;

use kira_core::slices::Slice;

pub struct AdeSlice;

impl Slice for AdeSlice {
    fn name(&self) -> &'static str {
        "ade"
    }
}
