//! The process around the app: the backend it starts, the calls that backend makes to the
//! desktop, and how the app ends. `main.rs` runs it, and so does the specs' real-window host.

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, OnceLock};
use std::thread::JoinHandle;

use gpui::{App, Application, QuitMode};
use kira_backend::Backend;
use kira_core::clock::Clock;
use kira_core::log;
use kira_core::persisted::{FileStorage, Persisted};
use kira_query::hub;

use crate::lifecycle::{Lifecycle, exit_inside_loop};
use crate::{host, os_events, start};

/// Why the app ends before it shows anything.
#[derive(Debug)]
pub struct Failure {
    pub message: String,
    /// The process exit code: one per cause, never 0.
    pub code: u8,
}

impl From<start::LaunchError> for Failure {
    fn from(error: start::LaunchError) -> Self {
        Self {
            message: error.to_string(),
            code: error.exit_code(),
        }
    }
}

pub use crate::start::data_dir;

/// The app's version, which the data program must share. The packaging script sets it.
pub const VERSION: &str = match option_env!("KIRA_APP_VERSION") {
    Some(version) => version,
    None => "0.0.0-dev",
};

/// The app before its event loop runs.
pub struct Desktop {
    version: &'static str,
    program: PathBuf,
    home: PathBuf,
    os_reports: os_events::Reports,
    calls: Arc<host::Host>,
    ui_jobs: async_channel::Receiver<host::UiJob>,
    lifecycle: Lifecycle,
}

impl Desktop {
    /// Readies the home at `data_dir`. The data program is `program`, else the one beside this
    /// binary, and must be of `version`.
    pub fn launch(
        version: &'static str,
        program: Option<PathBuf>,
        data_dir: &Path,
    ) -> Result<Self, Failure> {
        let program = start::program(program)?;
        start::prepare(data_dir)?;
        let (jobs, ui_jobs) = async_channel::unbounded();
        let lifecycle = Lifecycle::default();
        let calls = Arc::new(host::Host::new(jobs, lifecycle.clone()));
        Ok(Self {
            version,
            program,
            home: data_dir.to_owned(),
            os_reports: os_events::Reports::default(),
            calls,
            ui_jobs,
            lifecycle,
        })
    }

    /// The code the process ends with once the loop returns; 0 until something fails.
    pub fn exit_code(&self) -> Arc<AtomicU8> {
        self.lifecycle.code.clone()
    }

    /// The platform application, with the hooks that must be set before it runs.
    pub fn application(&self) -> Application {
        let application = application();
        os_events::hook_launch(&application, self.os_reports.clone());
        application
    }

    /// Starts the app inside the running loop. The backend opens the home off this thread; `ready`
    /// then gets it. The windows come from the backend, which alone decides when the app ends;
    /// then what waits is written and the backend ended.
    pub fn boot(self, cx: &mut App, ready: impl FnOnce(Arc<dyn Backend>, &mut App) + 'static) {
        let Self {
            version,
            program,
            home,
            os_reports,
            calls,
            ui_jobs,
            lifecycle,
        } = self;
        setup(cx);
        // Held for the app's life: after sleep the clock goes back to wall time.
        Clock::watch_drift(cx).detach();
        let settings = start::settings_path(&home);
        let storage = FileStorage::open(settings, cx);
        cx.set_global(Persisted(Rc::new(storage)));

        // Host calls reach the UI thread here, and `app.exit` ends the loop.
        cx.spawn(async move |cx| {
            while let Ok(job) = ui_jobs.recv().await {
                cx.update(|cx| job(cx));
            }
        })
        .detach();

        let (opening, started) = open_backend(version, program, home);
        let slot = opening.slot.clone();
        let failed = lifecycle.clone();
        cx.spawn(async move |cx| {
            // Closed with nothing in the slot: the start panicked.
            started.recv().await.ok();
            cx.update(|cx| match slot.get() {
                Some(Ok(backend)) => {
                    let backend = backend.clone();
                    backend.serve_host(calls);
                    // Fonts and theme: kira-ui's, from the first widgets on.
                    crate::start(backend.clone(), cx);
                    os_reports.bind(backend.clone());
                    os_events::watch(backend.clone(), cx);
                    watch_backend(failed, cx);
                    ready(backend, cx);
                }
                outcome => {
                    let (message, code) = match outcome {
                        Some(Err(failure)) => (failure.message.clone(), failure.code),
                        _ => {
                            let failure = Failure::from(start::LaunchError::Backend(
                                "the start ended early".into(),
                            ));
                            (failure.message, failure.code)
                        }
                    };
                    log::error("boot", &message, None);
                    failed.code.store(code, Ordering::SeqCst);
                    crate::window::open_launch_failure(message, cx);
                }
            });
        })
        .detach();

        // The save is written before the process ends: the backend's flush handshake of each
        // window has finished by the time `app.exit` arrives.
        // On macOS nothing after `run` happens, so the backend ends here.
        let mut opening = Some(opening);
        cx.on_app_quit(move |cx| {
            Persisted::flush(cx);
            if let Some(opening) = opening.take() {
                opening.end();
            }
            exit_inside_loop(lifecycle.code.load(Ordering::SeqCst));
            async {}
        })
        .detach();
    }
}

type Outcome = Result<Arc<dyn Backend>, Failure>;

/// The start of the backend, on a thread of its own.
struct Opening {
    thread: Option<JoinHandle<()>>,
    slot: Arc<OnceLock<Outcome>>,
}

impl Opening {
    /// Waits for a start that still runs, so a backup or an upgrade is never cut by our own exit,
    /// then ends the backend. Blocks before it returns: GPUI's time cap covers the future only.
    fn end(self) {
        if let Some(thread) = self.thread
            && thread.join().is_err()
        {
            log::error("boot", "the backend start panicked", None);
        }
        if let Some(Ok(backend)) = self.slot.get() {
            backend.shutdown();
        }
    }
}

/// The receiver hears once the start ended, either way.
fn open_backend(
    version: &'static str,
    program: PathBuf,
    home: PathBuf,
) -> (Opening, async_channel::Receiver<()>) {
    let slot = Arc::new(OnceLock::new());
    let (done, started) = async_channel::bounded(1);
    let into = slot.clone();
    let thread = std::thread::Builder::new()
        .name("backend start".into())
        .spawn(move || {
            let outcome = start::backend(version, program, &home).map_err(Failure::from);
            into.set(outcome).ok();
            // Nobody listens once the app quit.
            done.try_send(()).ok();
        });
    let thread = match thread {
        Ok(thread) => Some(thread),
        Err(error) => {
            let failure = start::LaunchError::Backend(error.to_string());
            slot.set(Err(failure.into())).ok();
            // The channel closes with the sender the failed spawn dropped.
            None
        }
    };
    (Opening { thread, slot }, started)
}

fn application() -> Application {
    crate::platform::plain_text_weight();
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

/// The backend ended by itself: the app says why, stays until the user leaves and ends with a
/// failure code.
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
