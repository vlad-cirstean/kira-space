//! The app without its process: what a window shows over a backend. `main.rs` starts the
//! sidecar; the UI specs' host passes a fake.

mod restart;
mod slices;
mod unsaved;
pub mod window;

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
