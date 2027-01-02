//! The process around the app: the backend it starts, the calls that backend makes to the
//! desktop, and how the app ends. `main.rs` runs it, and so does the specs' real-window host.

use std::fmt;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, OnceLock};
use std::thread::JoinHandle;
use std::time::Duration;

use gpui::{App, Application, QuitMode};
use kira_assembly::failure::Cause;
use kira_backend::Backend;
use kira_core::clock::Clock;
use kira_core::log;
use kira_core::persisted::{FileStorage, Persisted};
use kira_core::view::PRODUCT;
use kira_core::view::boot_failure::LaunchNotice;
use kira_query::hub;

use crate::lifecycle::{Lifecycle, exit_inside_loop};
use crate::{host, os_events, start};

/// Why the app ends before it shows anything.
#[derive(Clone, Debug)]
pub struct Failure {
    /// What goes to stderr.
    pub report: String,
    /// What the window says; none for a start that ends without one.
    pub notice: Option<LaunchNotice>,
    /// The process exit code.
    pub code: u8,
}

impl From<start::LaunchError> for Failure {
    fn from(error: start::LaunchError) -> Self {
        let code = error.exit_code();
        let said = error.to_string();
        match error {
            start::LaunchError::Held => Self {
                report: said,
                notice: None,
                code,
            },
            start::LaunchError::Failed { notice, report, .. } => Self {
                report,
                notice: Some(notice),
                code,
            },
            _ => {
                let title = kira_i18n::messages::boot_failure_title(PRODUCT);
                Self {
                    report: format!("{title}: {said}"),
                    notice: Some(LaunchNotice {
                        title: title.into(),
                        body: said.clone().into(),
                        details: said.into(),
                    }),
                    code,
                }
            }
        }
    }
}

impl Failure {
    /// Tells the log, then stderr: from a terminal that may be all there is. The window is the
    /// caller's, and comes last.
    pub fn announce(&self) {
        match &self.notice {
            Some(notice) => {
                log::error("boot", &notice.title, Some(&notice.details));
                eprintln!("{}", self.report);
            }
            None => log::error("boot", &self.report, None),
        }
    }

    /// The window to show, unless there is none or nobody watches.
    fn window(self) -> Option<LaunchNotice> {
        self.notice
            .filter(|_| kira_assembly::failure::alert_enabled())
    }
}

pub use crate::start::data_dir;

/// How long the home may take to open before a window says it is being prepared.
const PREPARING_AFTER: Duration = Duration::from_secs(1);

/// The start's thread ended without saying how.
#[derive(Debug)]
struct EndedEarly;

impl fmt::Display for EndedEarly {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the start ended early")
    }
}

impl std::error::Error for EndedEarly {}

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
        start::prepare(version, data_dir)?;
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

        let (opening, started) = open_backend(version, program, home.clone());
        let waiting = opening.slot.clone();
        cx.spawn(async move |cx| {
            cx.background_executor().timer(PREPARING_AFTER).await;
            if waiting.get().is_none() {
                cx.update(crate::window::open_preparing);
            }
        })
        .detach();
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
                    watch_backend(failed, version, home.clone(), cx);
                    ready(backend, cx);
                }
                outcome => {
                    let failure = match outcome {
                        Some(Err(failure)) => failure.clone(),
                        _ => Failure::from(start::failed(&Cause::Run(&EndedEarly), version, &home)),
                    };
                    failure.announce();
                    failed.code.store(failure.code, Ordering::SeqCst);
                    match failure.window() {
                        Some(notice) => crate::window::open_launch_failure(notice, cx),
                        None => cx.quit(),
                    }
                }
            });
        })
        .detach();

        // The save is written before the process ends: the backend's flush handshake of each
        // window has finished by the time `app.exit` arrives.
        // On macOS nothing after `run` happens, so the backend ends here.
        let mut opening = Some(opening);
        crate::new_key::end_on_quit(cx, move |cx| {
            Persisted::flush(cx);
            if let Some(opening) = opening.take() {
                opening.end();
            }
            exit_inside_loop(lifecycle.code.load(Ordering::SeqCst));
        });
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
    let failed_home = home.clone();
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
            slot.set(Err(Failure::from(start::failed(
                &Cause::Run(&error),
                version,
                &failed_home,
            ))))
            .ok();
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
    let code = failure.code;
    let Some(notice) = failure.window() else {
        return;
    };
    application().run(move |cx: &mut App| {
        setup(cx);
        cx.on_app_quit(move |_| {
            exit_inside_loop(code);
            async {}
        })
        .detach();
        crate::window::open_launch_failure(notice, cx);
    });
}

/// The backend ended by itself: the app says why, stays until the user leaves and ends with a
/// failure code.
fn watch_backend(lifecycle: Lifecycle, version: &'static str, home: PathBuf, cx: &mut App) {
    hub::on_gone(cx, move |gone, cx| {
        if lifecycle.exiting.load(Ordering::SeqCst) {
            return;
        }
        log::error("backend", "the backend ended", Some(gone));
        lifecycle.code.store(5, Ordering::SeqCst);
        let exiting = lifecycle.exiting.clone();
        let title = kira_i18n::messages::boot_failure_title(PRODUCT);
        let details = format!(
            "{PRODUCT} {version}\nLog folder: {}\n\n{gone}",
            home.join("logs").display()
        );
        crate::window::give_up(
            LaunchNotice {
                title: title.into(),
                body: gone.to_string().into(),
                details: details.into(),
            },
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
