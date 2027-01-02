//! The app: what a window shows over a backend ([`start`]), and the process around it
//! ([`desktop`]), which launches the sidecar. The UI specs' host passes [`start`] a fake.

pub mod desktop;
mod geometry;
mod host;
mod lifecycle;
#[cfg(target_os = "macos")]
mod macos;
mod menu;
#[cfg(not(target_os = "macos"))]
mod motion;
pub mod new_key;
pub mod os_events;
mod restart;
pub mod shortcut;
mod slices;
mod start;
mod unsaved;
pub mod window;

#[cfg(target_os = "macos")]
use macos as platform;

/// The twin of `macos.rs`: GPUI's own calls do here.
#[cfg(not(target_os = "macos"))]
mod platform {
    use std::path::PathBuf;

    use gpui::{App, ClipboardItem, DisplayId, Image, ImageFormat, Pixels, Point, Window};

    pub(crate) use crate::motion::watch as watch_reduce_motion;

    /// Only macOS thickens the glyphs it draws.
    pub(crate) fn plain_text_weight() {}

    /// The desktop's notification service takes a note from any process.
    pub(crate) fn notifies() -> bool {
        true
    }

    /// GPUI has no hide for one window.
    pub(crate) fn hide(window: &mut Window, _: &mut App) {
        // GPUI's test platform cannot minimise.
        if !cfg!(test) {
            window.minimize_window();
        }
    }

    /// GPUI's clipboard holds one image: the first.
    pub(crate) fn copy_images(
        format: ImageFormat,
        images: Vec<(PathBuf, Vec<u8>)>,
        cx: &mut App,
    ) -> bool {
        if let Some((_, bytes)) = images.into_iter().next() {
            cx.write_to_clipboard(ClipboardItem::new_image(&Image::from_bytes(format, bytes)));
        }
        true
    }

    /// Window positions are global here, so no screen has an origin of its own.
    pub(crate) fn display_origin(_: DisplayId) -> Point<Pixels> {
        Point::default()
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
