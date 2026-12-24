//! One task: its panel, files and review.

// Declared ahead of their first use: Cargo denies an unused dependency.
use async_channel as _;
use gpui as _;
use gpui_component as _;
use kira_ade_state as _;
use kira_editor as _;
use kira_git_state as _;
use kira_i18n as _;
use kira_markdown as _;
use kira_query as _;
use kira_review as _;
use kira_terminal as _;
use kira_ui as _;
use kira_wire as _;
use serde as _;
use serde_json as _;
use similar as _;

use kira_core::slices::Slice;

pub struct AdeTaskSlice;

impl Slice for AdeTaskSlice {
    fn name(&self) -> &'static str {
        "ade-task"
    }
}
