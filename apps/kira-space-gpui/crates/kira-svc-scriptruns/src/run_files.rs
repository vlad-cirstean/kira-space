//! The folder of the files a smart run's launch writes.

use std::path::{Path, PathBuf};

use kira_files::{Kind, Service};

const FOLDER: &str = "automations-mcp";

/// Where grants, ticked servers and agent settings of runs are written.
pub fn dir(home: &Path) -> PathBuf {
    home.join(FOLDER)
}

/// Removes the files of one run that no handle of this process owns.
pub fn remove(home: &Path, run_id: &str) {
    let host = Service::host();
    let pattern = dir(home).join(format!("{run_id}*"));
    let found = match host.glob(&pattern.to_string_lossy()) {
        Ok(found) => found,
        Err(error) => {
            tracing::warn!(scope = "scriptruns", %error, "list run files");
            return;
        }
    };
    for file in found {
        match host.remove(&file) {
            Ok(()) => {}
            Err(error) if error.kind() == Kind::NotFound => {}
            Err(error) => {
                tracing::warn!(scope = "scriptruns", run = run_id, %error, "remove run file");
            }
        }
    }
}
