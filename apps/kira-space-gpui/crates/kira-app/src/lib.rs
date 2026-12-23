//! The app without its process: what a window shows over a backend. `main.rs` starts the
//! sidecar; the UI specs' host passes a fake.

mod slices;
pub mod window;

use std::sync::Arc;

use gpui::{App, AppContext as _};
use kira_backend::Backend;
use kira_core::boot::Boot;
use kira_core::commands::Commands;
use kira_core::shortcuts;
use kira_core::slices::Slices;
use kira_core::tabs::access::TabStores;
use kira_core::windows::{FlushWiring, Windows};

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
    let slices = Slices::new(slices::all());
    let boot = cx.new(|cx| Boot::new(slices.boot_steps(), cx));
    window::install(backend, boot, slices, cx);
}
