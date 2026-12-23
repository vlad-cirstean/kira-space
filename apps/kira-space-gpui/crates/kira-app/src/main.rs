//! Kira Space, the desktop app: it starts the backend and shows the windows the backend opens.

mod host;
mod lifecycle;
mod slices;
mod start;
mod window;

use std::process::ExitCode;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use gpui::{App, AppContext as _};
use kira_backend::Backend;
use kira_core::boot::Boot;
use kira_core::clock::Clock;
use kira_core::commands::Commands;
use kira_core::log;
use kira_core::persisted::{FileStorage, Persisted};
use kira_core::shortcuts;
use kira_core::slices::Slices;
use kira_core::tabs::access::TabStores;
use kira_core::windows::{FlushWiring, Windows};
use kira_query::hub;

use crate::lifecycle::Lifecycle;

fn main() -> ExitCode {
    let data_dir = start::data_dir(std::env::args_os().skip(1));
    let (jobs, ui_jobs) = async_channel::unbounded();
    let lifecycle = Lifecycle::default();
    let host = Arc::new(host::Host::new(jobs, lifecycle.clone()));
    let backend = match start::backend(env!("CARGO_PKG_VERSION"), &data_dir, host) {
        Ok(backend) => backend,
        Err(error) => {
            let title = kira_i18n::messages::boot_failure_title("Kira Space");
            eprintln!("{title}: {error}");
            return ExitCode::from(error.exit_code());
        }
    };
    run(
        backend.clone(),
        start::settings_path(&data_dir),
        ui_jobs,
        &lifecycle,
    );
    backend.shutdown();
    ExitCode::from(lifecycle.code.load(Ordering::SeqCst))
}

/// Runs the app until it quits, then writes what waits. The windows come from the backend.
fn run(
    backend: Arc<dyn Backend>,
    settings: std::path::PathBuf,
    ui_jobs: async_channel::Receiver<host::UiJob>,
    lifecycle: &Lifecycle,
) {
    let lifecycle = lifecycle.clone();
    gpui_platform::application()
        .with_assets(gpui_kit_assets::Assets)
        .run(move |cx: &mut App| {
            gpui_component::init(cx);
            kira_query::client::install(backend.clone(), cx);
            kira_query::hub::install(backend.events(), cx);
            Clock::install_system(cx);
            // Held for the app's life: after sleep the clock goes back to wall time.
            Clock::watch_drift(cx).detach();
            // Registries the windows fill and the flush events read; a boot Retry must not
            // install them again.
            Windows::install(cx);
            FlushWiring::install(cx);
            TabStores::install(cx);
            let storage = FileStorage::open(settings, cx);
            cx.set_global(Persisted(Rc::new(storage)));
            // Fonts and theme: kira-ui's, from the first widgets on.
            shortcuts::bind(cx);
            Commands::install(cx);
            let slices = Slices::new(slices::all());
            slices.register_commands(cx);
            let boot = cx.new(|cx| Boot::new(slices.boot_steps(), cx));
            window::install(backend.clone(), boot, cx);

            // Host calls reach the UI thread here, and `app.exit` ends the loop.
            cx.spawn(async move |cx| {
                while let Ok(job) = ui_jobs.recv().await {
                    cx.update(|cx| job(cx));
                }
            })
            .detach();
            watch_backend(lifecycle, cx);
            // The save is written before the process ends: the backend's flush handshake of each
            // window has finished by the time `app.exit` arrives.
            cx.on_app_quit(|cx| {
                Persisted::flush(cx);
                async {}
            })
            .detach();
        });
}

/// A backend that ends on its own ends the app with a failure code.
fn watch_backend(lifecycle: Lifecycle, cx: &mut App) {
    hub::on_gone(cx, move |gone, cx| {
        if lifecycle.exiting.load(Ordering::SeqCst) {
            return;
        }
        log::error("backend", "the backend ended", Some(gone));
        lifecycle.code.store(5, Ordering::SeqCst);
        cx.quit();
    })
    .detach();
}
