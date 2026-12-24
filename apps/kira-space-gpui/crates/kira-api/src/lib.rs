//! HTTP and gRPC requests, their collections and environments.

// Declared ahead of their first use: Cargo denies an unused dependency.
use async_channel as _;
use kira_editor as _;
use serde as _;
use url as _;

pub mod curl;
mod menu;
mod ops;
mod panel;
mod report;
mod row;
mod start;
mod tabs;

use std::rc::Rc;

use gpui::{AnyView, App, AppContext as _, Entity, Window};
use kira_core::per_window::PerWindow;
use kira_core::slices::{ModuleDef, Slice, SliceWindow};
use kira_i18n::messages::catalog::studio;

use crate::panel::CollectionsPanel;

#[derive(Default)]
struct Host(Option<Entity<CollectionsPanel>>);

/// The window's one panel: the side bar draws it and the start view acts through it.
fn panel_of(win: &SliceWindow, window: &mut Window, cx: &mut App) -> Entity<CollectionsPanel> {
    let host = PerWindow::<Host>::of(&win.key, cx, |_| Host::default());
    if let Some(panel) = &host.read(cx).0 {
        return panel.clone();
    }
    let panel = cx.new(|cx| CollectionsPanel::new(win, window, cx));
    host.update(cx, |host, _| host.0 = Some(panel.clone()));
    panel
}

pub struct ApiSlice;

impl Slice for ApiSlice {
    fn name(&self) -> &'static str {
        "api"
    }

    fn modules(&self) -> Vec<ModuleDef> {
        let mut module = ModuleDef::new("api", studio::MODE_API_LABEL, "globe");
        module.panel = Some(Rc::new(
            |win: &SliceWindow, window: &mut Window, cx: &mut App| -> AnyView {
                panel_of(win, window, cx).into()
            },
        ));
        module.start = Some(Rc::new(
            |win: &SliceWindow, window: &mut Window, cx: &mut App| -> AnyView {
                let panel = panel_of(win, window, cx);
                cx.new(|_| start::ApiStart::new(win, panel)).into()
            },
        ));
        vec![module]
    }

    /// Made with the window, so the module's chords hold with the side bar closed.
    fn window_hosts(&self, win: &SliceWindow, window: &mut Window, cx: &mut App) -> Vec<AnyView> {
        panel_of(win, window, cx);
        Vec::new()
    }
}
