//! Kira Space, the desktop app: it starts the backend and shows the windows the backend opens.

mod host;
mod lifecycle;
mod start;

use std::process::ExitCode;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use gpui::{App, QuitMode};
use kira_backend::Backend;
use kira_core::clock::Clock;
use kira_core::log;
use kira_core::persisted::{FileStorage, Persisted};
use kira_query::hub;

use crate::lifecycle::{Lifecycle, exit_inside_loop};

/// The shell's version, which the backend must share. The packaging script sets it.
const VERSION: &str = match option_env!("KIRA_APP_VERSION") {
    Some(version) => version,
    None => "0.0.0-dev",
};

fn main() -> ExitCode {
    let data_dir = start::data_dir(std::env::args_os().skip(1));
    let (jobs, ui_jobs) = async_channel::unbounded();
    let lifecycle = Lifecycle::default();
    let host = Arc::new(host::Host::new(jobs.clone(), lifecycle.clone()));
    let backend = match start::backend(VERSION, &data_dir, host, lifecycle.exiting.clone()) {
        Ok(backend) => backend,
        Err(error) => {
            let title = kira_i18n::messages::boot_failure_title("Kira Space");
            eprintln!("{title}: {error}");
            show_failure(error.to_string(), error.exit_code());
            return ExitCode::from(error.exit_code());
        }
    };
    run(
        backend,
        start::settings_path(&data_dir),
        (jobs, ui_jobs),
        &lifecycle,
    );
    ExitCode::from(lifecycle.code.load(Ordering::SeqCst))
}

/// What a window needs before it can draw: components, clock, fonts and theme.
fn setup(cx: &mut App) {
    gpui_component::init(cx);
    Clock::install_system(cx);
    if let Err(error) = cx.text_system().add_fonts(kira_ui::fonts::all()) {
        log::error("boot", "fonts", Some(&error));
    }
    kira_ui::theme::apply(cx);
}

/// A window with the launch error, shown until the user quits: from a launcher, stderr is unseen.
fn show_failure(message: String, code: u8) {
    gpui_platform::application()
        .with_assets(gpui_kit_assets::AllAssets)
        .with_quit_mode(QuitMode::Explicit)
        .run(move |cx: &mut App| {
            setup(cx);
            cx.on_app_quit(move |_| {
                exit_inside_loop(code);
                async {}
            })
            .detach();
            kira_app::window::open_launch_failure(message, cx);
        });
}

/// Runs the app until it quits, then writes what waits and ends the backend. The windows come from
/// the backend, which alone decides when the app ends.
fn run(
    backend: Arc<dyn Backend>,
    settings: std::path::PathBuf,
    (jobs, ui_jobs): (
        async_channel::Sender<host::UiJob>,
        async_channel::Receiver<host::UiJob>,
    ),
    lifecycle: &Lifecycle,
) {
    let lifecycle = lifecycle.clone();
    kira_app::hold_terminate({
        let (backend, lifecycle) = (backend.clone(), lifecycle.clone());
        move || {
            let may = lifecycle.may_end();
            if !may {
                if lifecycle.failed() {
                    jobs.try_send(Box::new(kira_app::window::quit)).ok();
                } else {
                    backend.quit();
                }
            }
            may
        }
    });
    let application = gpui_platform::application()
        .with_assets(gpui_kit_assets::AllAssets)
        .with_quit_mode(QuitMode::Explicit);
    kira_app::os_events::hook_launch(&application, backend.clone());
    application.run(move |cx: &mut App| {
        setup(cx);
        // Held for the app's life: after sleep the clock goes back to wall time.
        Clock::watch_drift(cx).detach();
        let storage = FileStorage::open(settings, cx);
        cx.set_global(Persisted(Rc::new(storage)));
        // Fonts and theme: kira-ui's, from the first widgets on.
        kira_app::start(backend.clone(), cx);
        kira_app::os_events::watch(backend.clone(), cx);

        // Host calls reach the UI thread here, and `app.exit` ends the loop.
        cx.spawn(async move |cx| {
            while let Ok(job) = ui_jobs.recv().await {
                cx.update(|cx| job(cx));
            }
        })
        .detach();
        watch_backend(lifecycle.clone(), cx);
        // The save is written before the process ends: the backend's flush handshake of each
        // window has finished by the time `app.exit` arrives.
        // On macOS nothing after `run` happens, so the backend ends here.
        cx.on_app_quit(move |cx| {
            Persisted::flush(cx);
            // Blocks before it returns: GPUI's time cap covers the future only.
            backend.shutdown();
            exit_inside_loop(lifecycle.code.load(Ordering::SeqCst));
            async {}
        })
        .detach();
    });
}

/// The relay gave up: the app says why, stays until the user leaves and ends with a failure code.
fn watch_backend(lifecycle: Lifecycle, cx: &mut App) {
    hub::on_gone(cx, move |gone, cx| {
        if lifecycle.exiting.load(Ordering::SeqCst) {
            return;
        }
        log::error("backend", "the backend ended", Some(gone));
        lifecycle.code.store(5, Ordering::SeqCst);
        let exiting = lifecycle.exiting.clone();
        kira_app::window::give_up(
            gone.to_string(),
            move |cx| {
                // What macOS asks on the way out is answered.
                exiting.store(true, Ordering::SeqCst);
                cx.quit();
            },
            cx,
        );
    })
    .detach();
}
