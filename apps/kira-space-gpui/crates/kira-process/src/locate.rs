//! Finds a program: `PATH` first, then fixed candidates.

use std::ffi::OsStr;
use std::io;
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

/// The program of `argv` as a start takes it: a name with a slash as it is (`None`), a bare name
/// looked up in this process's `PATH`, not in the child's.
pub(crate) fn program_path(program: &OsStr) -> io::Result<Option<PathBuf>> {
    if program.as_encoded_bytes().contains(&b'/') {
        return Ok(None);
    }
    let path = std::env::var_os("PATH");
    look_path(program, path.as_deref())
        .map(Some)
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                format!("exec: {program:?}: executable file not found in $PATH"),
            )
        })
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
