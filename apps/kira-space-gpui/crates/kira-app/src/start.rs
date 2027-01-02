//! Starts the backend in this process, and the Go data program that ships beside the app.

use std::ffi::OsString;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use kira_assembly::failure::{Cause, Install, classify};
use kira_assembly::{Clock as _, Doors, Options, Seams, SystemClock};
use kira_backend::Backend;
use kira_core::view::boot_failure::LaunchNotice;

const DATA_PROGRAM: &str = "kira-data";
const SETTINGS_FILE: &str = "ui-settings.json";

/// Why the app ends before it shows anything.
#[derive(Debug)]
pub(crate) enum LaunchError {
    OwnPath(std::io::Error),
    ProgramMissing(PathBuf),
    /// The home belongs to another copy, which is not an error: this one ends well.
    Held,
    /// The start failed: what the person is told, and the same for a terminal and the log.
    Failed {
        step: &'static str,
        notice: LaunchNotice,
        report: String,
    },
}

impl LaunchError {
    /// The process exit code: one per cause, never 0.
    pub(crate) fn exit_code(&self) -> u8 {
        match self {
            Self::OwnPath(_) => 2,
            Self::ProgramMissing(_) => 3,
            Self::Held => 0,
            Self::Failed { .. } => 1,
        }
    }
}

impl fmt::Display for LaunchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OwnPath(error) => write!(f, "cannot find the app's own path: {error}"),
            Self::ProgramMissing(path) => {
                write!(f, "the data program is missing at {}", path.display())
            }
            Self::Held => write!(f, "another copy of the app has this data folder"),
            Self::Failed { step, notice, .. } => write!(f, "{step}: {}", notice.title),
        }
    }
}

impl std::error::Error for LaunchError {}
/// Words the failure of one step of the start.
pub(crate) fn failed(cause: &Cause<'_>, version: &str, home: &Path) -> LaunchError {
    let install = Install { version, home };
    match classify(cause, &install) {
        None => LaunchError::Held,
        Some(failure) => LaunchError::Failed {
            step: failure.step,
            report: failure.report(&install, &SystemClock),
            notice: LaunchNotice {
                title: failure.headline.clone().into(),
                body: failure.body(&install).into(),
                details: failure.copy_text(&install).into(),
            },
        },
    }
}

/// The data directory: `--data-dir`, else `KIRA_SPACE_HOME`, else `~/.kira-space`.
/// The last two are the backend's own rule, so both sides name one directory.
pub fn data_dir(args: impl IntoIterator<Item = OsString>) -> PathBuf {
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        if arg == "--data-dir" {
            if let Some(dir) = args.next() {
                return dir.into();
            }
        } else if let Some(dir) = arg.to_str().and_then(|a| a.strip_prefix("--data-dir=")) {
            return dir.into();
        }
    }
    if let Some(home) = std::env::var_os("KIRA_SPACE_HOME").filter(|home| !home.is_empty()) {
        return home.into();
    }
    let user = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"));
    PathBuf::from(user.unwrap_or_else(|| ".".into())).join(".kira-space")
}

pub(crate) fn settings_path(data_dir: &Path) -> PathBuf {
    data_dir.join(SETTINGS_FILE)
}

/// The data program: `program`, else the one beside the app.
pub(crate) fn program(program: Option<PathBuf>) -> Result<PathBuf, LaunchError> {
    let program = match program {
        Some(program) => program,
        None => std::env::current_exe()
            .map_err(LaunchError::OwnPath)?
            .with_file_name(format!("{DATA_PROGRAM}{}", std::env::consts::EXE_SUFFIX)),
    };
    if !program.is_file() {
        return Err(LaunchError::ProgramMissing(program));
    }
    Ok(program)
}

/// Makes the home's folders and starts the log in them, before anything that may fail.
pub(crate) fn prepare(version: &str, home: &Path) -> Result<(), LaunchError> {
    kira_assembly::ensure_layout(home)
        .map_err(|error| failed(&Cause::Open(&error), version, home))?;
    let logs = home.join("logs");
    kira_log::init(kira_log::Target::Daily(logs.clone()), false)
        .map_err(|error| failed(&Cause::Logging(&error), version, home))?;
    kira_log::hook_panics();
    kira_log::sweep(&logs, SystemClock.now().timestamp());
    Ok(())
}

/// Opens the home and starts the backend over the data program. Blocks for a backup and an upgrade
/// of the home, so never on the UI thread.
pub(crate) fn backend(
    version: &str,
    program: PathBuf,
    home: &Path,
) -> Result<Arc<dyn Backend>, LaunchError> {
    let opened = kira_assembly::open(home, version, &Seams::default())
        .map_err(|error| failed(&Cause::Open(&error), version, home))?;
    let doors = Doors::default();
    let upstream = kira_assembly::data_program(program, version.to_owned(), &doors)
        .map_err(|error| failed(&Cause::Run(&error), version, home))?;
    kira_assembly::start(Options {
        upstream: Some(upstream),
        doors,
        ..Options::new(opened)
    })
    .map_err(|error| failed(&Cause::Run(&error), version, home))
}
