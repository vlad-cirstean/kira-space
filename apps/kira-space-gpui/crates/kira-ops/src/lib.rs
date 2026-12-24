//! Docker and automations.

// Declared ahead of their first use: Cargo denies an unused dependency.
use async_channel as _;
use kira_studio as _;
use kira_terminal as _;

use std::rc::Rc;

use gpui::{AnyView, App, AppContext as _, Window};
pub(crate) use kira_core::behaviour::query::matches_query;
use kira_core::slices::{ModuleDef, Slice, SliceWindow};
use kira_i18n::messages::catalog::common;

pub mod automations;
pub mod docker;

pub struct OpsSlice;

impl Slice for OpsSlice {
    fn window_hosts(&self, win: &SliceWindow, window: &mut Window, cx: &mut App) -> Vec<AnyView> {
        let host = cx.new(|cx| docker::DockerHost::new(win, window, cx));
        let automations = automations::Win::of(win);
        let files = cx.new(|cx| {
            automations::Host::<automations::FileDialog>::new(automations.clone(), window, cx)
        });
        let runs =
            cx.new(|cx| automations::Host::<automations::RunDialog>::new(automations, window, cx));
        vec![host.into(), files.into(), runs.into()]
    }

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
        let mut runs = ModuleDef::new(
            "automations",
            common::MODULE_AUTOMATIONS_LABEL,
            "terminal-bash",
        );
        runs.panel = Some(Rc::new(|win: &SliceWindow, window, cx: &mut App| {
            cx.new(|cx| automations::SidePanel::new(win, window, cx))
                .into()
        }));
        runs.start = Some(Rc::new(|win: &SliceWindow, _, cx: &mut App| {
            cx.new(|cx| automations::StartView::new(win, cx)).into()
        }));
        vec![module, runs]
    }
}
