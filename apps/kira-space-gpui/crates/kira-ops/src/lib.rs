//! Docker and automations.

// Declared ahead of their first use: Cargo denies an unused dependency.
use async_channel as _;
use kira_editor as _;
use kira_studio as _;
use kira_terminal as _;
use serde_json as _;

use std::rc::Rc;

use gpui::{App, AppContext as _};
use kira_core::slices::{ModuleDef, Slice, SliceWindow};
use kira_i18n::messages::catalog::common;

pub mod automations;
pub mod docker;

pub struct OpsSlice;

impl Slice for OpsSlice {
    fn name(&self) -> &'static str {
        "ops"
    }

    fn modules(&self) -> Vec<ModuleDef> {
        let mut module = ModuleDef::new("docker", common::PRODUCT_DOCKER_LABEL, "vm");
        module.tab_strip = false;
        module.panel = Some(Rc::new(|win: &SliceWindow, window, cx: &mut App| {
            cx.new(|cx| docker::DockerPanel::new(win, window, cx))
                .into()
        }));
        module.main = Some(Rc::new(|win: &SliceWindow, _, cx: &mut App| {
            cx.new(|cx| docker::DockerView::new(win, cx)).into()
        }));
        vec![module]
    }
}

/// Case-insensitive substring match on the trimmed query; an empty one matches everything.
fn matches_query(text: &str, query: &str) -> bool {
    let needle = query.trim().to_lowercase();
    needle.is_empty() || text.to_lowercase().contains(&needle)
}
