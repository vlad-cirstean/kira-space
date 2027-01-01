//! Which state folder and which runner home a command talks to.

use std::env;
use std::io;
use std::path::{Path, PathBuf};

use kira_base::path::space_home;
use kira_files::Service;
use kira_runner_client::daemon::STATE_ENV;

/// The runner home on a host container's work volume.
const HOST_WORK_RUNNER: &str = "/kira/work/runner";

/// A variable that is set and not empty.
pub(crate) fn variable(name: &str) -> Option<PathBuf> {
    env::var_os(name)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

fn user_home() -> io::Result<PathBuf> {
    variable("HOME").ok_or_else(|| io::Error::other("$HOME is not defined"))
}

/// The state folder of this version's daemon, used without `--state`.
pub(crate) fn default_state(version: &str) -> io::Result<PathBuf> {
    Ok(user_home()?.join(".kira").join("runner").join(version))
}

/// The state folder a helper of git dials: git passes no flags through `ext::`, so the daemon
/// names its folder in the environment.
pub(crate) fn helper_state(version: &str) -> io::Result<PathBuf> {
    match variable(STATE_ENV) {
        Some(state) => Ok(state),
        None => default_state(version),
    }
}

fn is_dir(path: &Path) -> bool {
    Service::host_private()
        .stat(path)
        .is_ok_and(|info| info.is_dir())
}

/// The runner home `list` and `stop` scan: the parent of the daemon's state folder, else the
/// desktop's, else a host container's, else the one below the user's home.
pub(crate) fn runner_home() -> io::Result<PathBuf> {
    if let Some(state) = variable(STATE_ENV) {
        return Ok(state.parent().map(PathBuf::from).unwrap_or(state));
    }
    let desktop = space_home().map(|home| home.join("runner"));
    if let Some(home) = desktop.filter(|home| is_dir(home)) {
        return Ok(home);
    }
    let host = PathBuf::from(HOST_WORK_RUNNER);
    if is_dir(&host) {
        return Ok(host);
    }
    Ok(user_home()?.join(".kira").join("runner"))
}
