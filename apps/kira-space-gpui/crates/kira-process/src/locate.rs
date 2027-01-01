//! Finds a program: `PATH` first, then fixed candidates.

use std::ffi::OsStr;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};

/// A search: the hit, and every path considered, in order, so a miss is explainable.
#[derive(Debug)]
pub struct Located {
    pub path: Option<PathBuf>,
    pub probed: Vec<String>,
}

/// A regular file with an executable bit.
pub fn is_executable(path: &Path) -> bool {
    std::fs::metadata(path)
        .is_ok_and(|info| info.is_file() && info.permissions().mode() & 0o111 != 0)
}

/// The first hit of `name` in `path`. A relative hit is refused, as Go's `exec.LookPath` does.
pub fn look_path(name: impl AsRef<OsStr>, path: Option<&OsStr>) -> Option<PathBuf> {
    which::which_in_global(name, path)
        .ok()?
        .next()
        .filter(|found| found.is_absolute())
}

/// `name` on `path`, else the first executable candidate. A miss lists `<name> (on PATH)` first.
pub fn locate(name: &str, path: Option<&OsStr>, candidates: &[PathBuf]) -> Located {
    if let Some(found) = look_path(name, path) {
        let probed = vec![found.display().to_string()];
        return Located {
            path: Some(found),
            probed,
        };
    }
    let mut probed = vec![format!("{name} (on PATH)")];
    for candidate in candidates {
        probed.push(candidate.display().to_string());
        if is_executable(candidate) {
            return Located {
                path: Some(candidate.clone()),
                probed,
            };
        }
    }
    Located { path: None, probed }
}
