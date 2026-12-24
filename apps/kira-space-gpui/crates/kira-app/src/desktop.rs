//! The process around the app: the backend it launches, the calls that backend makes to the
//! desktop, and how the app ends. `main.rs` runs it, and so does the specs' real-window host.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

use gpui::{App, Application, QuitMode};
use kira_backend::Backend;
use kira_core::clock::Clock;
use kira_core::log;
use kira_core::persisted::{FileStorage, Persisted};
use kira_query::hub;

use crate::lifecycle::{Lifecycle, exit_inside_loop};
use crate::{host, launch, os_events};

/// Why the app ends before it shows anything.
#[derive(Debug)]
pub struct Failure {
    pub message: String,
    /// The process exit code: one per cause, never 0.
    pub code: u8,
}

/// The data directory: `--data-dir`, else `KIRA_SPACE_HOME`, else `~/.kira-space`.
pub fn data_dir(args: impl IntoIterator<Item = OsString>) -> PathBuf {
    launch::data_dir(args)
}

/// The app over its launched backend, before its event loop runs.
pub struct Desktop {
    backend: Arc<dyn Backend>,
    settings: PathBuf,
    jobs: async_channel::Sender<host::UiJob>,
    ui_jobs: async_channel::Receiver<host::UiJob>,
    lifecycle: Lifecycle,
}

impl Desktop {
    /// Starts the backend: `program`, else the one beside this binary. `version` must be its own.
    pub fn launch(
        version: &'static str,
        program: Option<PathBuf>,
        data_dir: &Path,
    ) -> Result<Self, Failure> {
        let (jobs, ui_jobs) = async_channel::unbounded();
        let lifecycle = Lifecycle::default();
        let calls = Arc::new(host::Host::new(jobs.clone(), lifecycle.clone()));
        let exiting = lifecycle.exiting.clone();
        let backend =
            launch::backend(version, program, data_dir, calls, exiting).map_err(|error| {
                Failure {
                    message: error.to_string(),
                    code: error.exit_code(),
                }
            })?;
        Ok(Self {
            backend,
            settings: launch::settings_path(data_dir),
            jobs,
            ui_jobs,
            lifecycle,
        })
    }

    pub fn backend(&self) -> Arc<dyn Backend> {
        self.backend.clone()
    }

    /// The code the process ends with once the loop returns; 0 until something fails.
    pub fn exit_code(&self) -> Arc<AtomicU8> {
        self.lifecycle.code.clone()
    }

    /// The platform application, with the hooks that must be set before it runs.
    pub fn application(&self) -> Application {
        crate::hold_terminate({
            let (backend, lifecycle) = (self.backend.clone(), self.lifecycle.clone());
            let jobs = self.jobs.clone();
            move || {
                let may = lifecycle.may_end();
                if !may {
                    if lifecycle.failed() {
                        jobs.try_send(Box::new(crate::window::quit)).ok();
                    } else {
                        backend.quit();
                    }
                }
                may
            }
        });
        let application = application();
        os_events::hook_launch(&application, self.backend.clone());
        application
    }

    /// Starts the app inside the running loop. The windows come from the backend, which alone
    /// decides when the app ends; then what waits is written and the backend ended.
    pub fn boot(self, cx: &mut App) {
        let Self {
            backend,
            settings,
            jobs: _,
            ui_jobs,
            lifecycle,
        } = self;
        setup(cx);
        // Held for the app's life: after sleep the clock goes back to wall time.
        Clock::watch_drift(cx).detach();
        let storage = FileStorage::open(settings, cx);
        cx.set_global(Persisted(Rc::new(storage)));
        // Fonts and theme: kira-ui's, from the first widgets on.
        crate::start(backend.clone(), cx);
        os_events::watch(backend.clone(), cx);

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
    }
}

fn application() -> Application {
    gpui_platform::application()
        .with_assets(gpui_kit_assets::AllAssets)
        .with_quit_mode(QuitMode::Explicit)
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
pub fn show_failure(failure: Failure) {
    let Failure { message, code } = failure;
    application().run(move |cx: &mut App| {
        setup(cx);
        cx.on_app_quit(move |_| {
            exit_inside_loop(code);
            async {}
        })
        .detach();
        crate::window::open_launch_failure(message, cx);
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
        crate::window::give_up(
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
