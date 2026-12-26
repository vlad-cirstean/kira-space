//! Docker and automations.

// Declared ahead of their first use: Cargo denies an unused dependency.
use async_channel as _;
use kira_studio as _;
use kira_terminal as _;

use std::rc::Rc;

use gpui::{AnyView, App, AppContext as _, Window};
use kira_core::actions::{Actions, OpenRun, RunAction, RunAutomation};
use kira_core::ade_pages::RepoFileSlot;
pub(crate) use kira_core::behaviour::query::matches_query;
use kira_core::commands::Registration;
use kira_core::slices::{ModuleDef, PromptFactory, Slice, SliceWindow};
use kira_core::tabs::kinds::{SCRIPT_RUN, TERMINAL};
use kira_i18n::messages::catalog::common;
use kira_wire::Json;
use kira_wire::model::TabRecord;
use kira_wire::prompts::Kind;

pub mod automations;
mod choice;
mod config_pane;
mod copy;
pub mod docker;
mod repo_file;

pub struct OpsSlice;

impl Slice for OpsSlice {
    fn window_hosts(&self, win: &SliceWindow, window: &mut Window, cx: &mut App) -> Vec<AnyView> {
        cx.set_global(RepoFileSlot(Rc::new(repo_file::build)));
        let host = cx.new(|cx| docker::DockerHost::new(win, window, cx));
        let win = automations::Win::of(win);
        win.register(window, cx);
        let files = automations::host::<automations::FileDialog>(win.clone(), window, cx);
        let runs = automations::host::<automations::RunDialog>(win.clone(), window, cx);
        let confirms = automations::host::<automations::ScheduleConfirm>(win.clone(), window, cx);
        let targets = automations::host::<automations::TargetDialog>(win.clone(), window, cx);
        let restores = automations::host::<automations::RestoreSheet>(win, window, cx);
        vec![
            host.into(),
            files.into(),
            runs.into(),
            confirms.into(),
            targets.into(),
            restores.into(),
        ]
    }

    fn name(&self) -> &'static str {
        "ops"
    }

    fn prompts(&self) -> Vec<(Kind, PromptFactory)> {
        let schedule: PromptFactory = Rc::new(automations::ScheduleConfirm::routed);
        vec![(Kind::SCHEDULE, schedule)]
    }

    fn tab_header(
        &self,
        tab: &TabRecord,
        win: &SliceWindow,
        _window: &mut Window,
        cx: &mut App,
    ) -> Option<AnyView> {
        script_strip(automations::Part::Status, tab, win, cx)
    }

    fn tab_footer(
        &self,
        tab: &TabRecord,
        win: &SliceWindow,
        _window: &mut Window,
        cx: &mut App,
    ) -> Option<AnyView> {
        script_strip(automations::Part::Outcome, tab, win, cx)
    }

    fn register_commands(
        &self,
        win: &SliceWindow,
        window: &mut Window,
        cx: &mut App,
    ) -> Vec<Registration> {
        let win = automations::Win::of(win);
        let acted = win.clone();
        let asked = win.clone();
        vec![
            Actions::serve::<RunAutomation>(
                window,
                move |run, _, cx| automations::run_for_task(&asked, run, cx),
                cx,
            ),
            Actions::serve::<OpenRun>(
                window,
                move |open, _, cx| automations::open_listed_run(&win, &open, cx),
                cx,
            ),
            Actions::serve::<RunAction>(
                window,
                move |action, _, cx| automations::run_action(&acted, &action, cx),
                cx,
            ),
        ]
    }

    fn tab_view(
        &self,
        tab: &TabRecord,
        win: &SliceWindow,
        _window: &mut Window,
        cx: &mut App,
    ) -> Option<AnyView> {
        (tab.kind == SCRIPT_RUN)
            .then(|| cx.new(|cx| automations::RunView::new(tab, win, cx)).into())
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
        let mut automations = ModuleDef::new(
            "automations",
            common::MODULE_AUTOMATIONS_LABEL,
            "terminal-bash",
        );
        automations.panel = Some(Rc::new(|win: &SliceWindow, window, cx: &mut App| {
            cx.new(|cx| automations::SidePanel::new(win, window, cx))
                .into()
        }));
        automations.start = Some(Rc::new(|win: &SliceWindow, _, cx: &mut App| {
            cx.new(|cx| automations::StartView::new(win, cx)).into()
        }));
        vec![module, automations]
    }
}

/// One part of the strip around a script's terminal tab.
fn script_strip(
    part: automations::Part,
    tab: &TabRecord,
    win: &SliceWindow,
    cx: &mut App,
) -> Option<AnyView> {
    let script = tab.kind == TERMINAL
        && tab.state.get("launchKind").and_then(Json::as_str) == Some("script");
    script.then(|| {
        cx.new(|cx| automations::ScriptStrip::new(part, &tab.id, win, cx))
            .into()
    })
}
