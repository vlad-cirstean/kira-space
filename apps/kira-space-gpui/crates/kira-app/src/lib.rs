//! The app: what a window shows over a backend ([`start`]), and the process around it
//! ([`desktop`]), which launches the sidecar. The UI specs' host passes [`start`] a fake.

pub mod desktop;
mod geometry;
mod host;
mod launch;
mod lifecycle;
#[cfg(target_os = "macos")]
mod macos;
mod menu;
pub mod os_events;
mod restart;
pub mod shortcut;
mod slices;
mod unsaved;
pub mod window;

#[cfg(target_os = "macos")]
use macos as platform;

/// The twin of `macos.rs`: GPUI's own calls do here.
#[cfg(not(target_os = "macos"))]
mod platform {
    use gpui::{App, Bounds, Pixels, Point, Window};

    use crate::geometry::Screen;

    /// The desktop's notification service takes a note from any process.
    pub(crate) fn notifies() -> bool {
        true
    }

    /// Linux draws no native menu, so nothing asks for this.
    pub(crate) fn about(_: &mut App) {}

    /// GPUI has no hide for one window.
    pub(crate) fn hide(window: &mut Window, _: &mut App) {
        // GPUI's test platform cannot minimise.
        if !cfg!(test) {
            window.minimize_window();
        }
    }

    /// Window positions are global here, so no screen has an origin of its own.
    pub(crate) fn screens(cx: &App) -> Vec<Screen> {
        let primary = cx.primary_display().map(|display| display.id());
        let mut displays = cx.displays();
        displays.sort_by_key(|display| Some(display.id()) != primary);
        displays
            .iter()
            .map(|display| Screen {
                id: display.id(),
                origin: Point::default(),
                visible: display.visible_bounds(),
            })
            .collect()
    }

    pub(crate) fn bounds(window: &Window) -> Bounds<Pixels> {
        window.bounds()
    }
}

use std::sync::Arc;

use gpui::{App, AppContext as _};
use kira_ade::BoardTasks;
use kira_backend::Backend;
use kira_core::boot::Boot;
use kira_core::commands::Commands;
use kira_core::shortcuts;
use kira_core::slices::Slices;
use kira_core::tabs::access::TabStores;
use kira_core::windows::{FlushWiring, Windows};
use kira_shell::AgentTasks;

/// Registries, slices and the app's boot over `backend`. The caller has run
/// `gpui_component::init` and installed the clock and `Persisted`.
pub fn start(backend: Arc<dyn Backend>, cx: &mut App) {
    kira_query::client::install(backend.clone(), cx);
    kira_query::hub::install(backend.events(), cx);
    // Registries the windows fill and the flush events read; a boot Retry must not install them
    // again.
    Windows::install(cx);
    FlushWiring::install(cx);
    TabStores::install(cx);
    shortcuts::bind(cx);
    Commands::install(cx);
    carry_agent_tasks(cx);
    restart::watch(cx);
    let slices = Slices::new(slices::all());
    let boot = cx.new(|cx| Boot::new(slices.boot_steps(), cx));
    window::install(backend, boot, slices, cx);
    menu::install(cx);
}

/// A clicked note's task reaches the board, and the board's selection the shell's focus report.
fn carry_agent_tasks(cx: &mut App) {
    cx.observe_global::<AgentTasks>(|cx| {
        for (window_key, task_id) in AgentTasks::take_asked(cx) {
            BoardTasks::ask(window_key, task_id, cx);
        }
    })
    .detach();
    cx.observe_global::<BoardTasks>(|cx| AgentTasks::set_shown(BoardTasks::shown(cx), cx))
        .detach();
}

/// Asks `may` before macOS ends the app on its own, from the Dock or at logout; `false` holds it,
/// and `may` has then asked the backend to quit. Call before the app runs. Elsewhere nothing
/// ends the app behind the backend's back.
pub fn hold_terminate(may: impl Fn() -> bool + Send + Sync + 'static) {
    #[cfg(target_os = "macos")]
    macos::hold_terminate(Box::new(may));
    #[cfg(not(target_os = "macos"))]
    drop(may);
}
