//! Starts the Go backend that ships beside the app.

use std::ffi::OsString;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use kira_backend::relay::{Policy, Relay};
use kira_backend::{Backend, HostCalls, StartError, StartOptions, start};

const BACKEND_NAME: &str = "kira-backend";
const SETTINGS_FILE: &str = "ui-settings.json";

/// Why the app ends before it shows anything.
#[derive(Debug)]
pub(crate) enum LaunchError {
    OwnPath(std::io::Error),
    BackendMissing(PathBuf),
    Backend(StartError),
}

impl LaunchError {
    /// The process exit code: one per cause, never 0.
    pub(crate) fn exit_code(&self) -> u8 {
        match self {
            Self::OwnPath(_) => 2,
            Self::BackendMissing(_) => 3,
            Self::Backend(_) => 4,
        }
    }
}

impl fmt::Display for LaunchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OwnPath(error) => write!(f, "cannot find the app's own path: {error}"),
            Self::BackendMissing(path) => write!(f, "the backend is missing at {}", path.display()),
            Self::Backend(error) => write!(f, "cannot start the backend: {error}"),
        }
    }
}

impl std::error::Error for LaunchError {}

/// The data directory: `--data-dir`, else `KIRA_SPACE_HOME`, else `~/.kira-space`.
/// The last two are the backend's own rule, so both sides name one directory.
pub(crate) fn data_dir(args: impl IntoIterator<Item = OsString>) -> PathBuf {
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

/// Starts the backend with `host` answering from its first call, behind a relay that replaces it
/// when it dies. `program` defaults to the one beside the app. `exiting` is set once the backend
/// asked to exit.
pub(crate) fn backend(
    version: &'static str,
    program: Option<PathBuf>,
    data_dir: &Path,
    host: Arc<dyn HostCalls>,
    exiting: Arc<AtomicBool>,
) -> Result<Arc<dyn Backend>, LaunchError> {
    let program = match program {
        Some(program) => program,
        None => std::env::current_exe()
            .map_err(LaunchError::OwnPath)?
            .with_file_name(format!("{BACKEND_NAME}{}", std::env::consts::EXE_SUFFIX)),
    };
    if !program.is_file() {
        return Err(LaunchError::BackendMissing(program));
    }
    let data_dir = data_dir.to_owned();
    let options = move || {
        let mut options = StartOptions::new(&program, version);
        options
            .envs
            .push(("KIRA_SPACE_HOME".into(), data_dir.as_os_str().into()));
        options.host = Some(host.clone());
        options
    };
    let first = start(options()).map_err(LaunchError::Backend)?;
    let again = move || {
        let mut options = options();
        // Keeps the rows of windows that are still open here.
        options.args.push("--restarted".into());
        start(options)
    };
    let relay =
        Relay::new(first, exiting, Policy::default(), again).map_err(LaunchError::Backend)?;
    Ok(Arc::new(relay))
}
