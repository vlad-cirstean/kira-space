use std::fs;
use std::path::Path;

use jiff::Timestamp;

/// A fixed 30 days, not the op log's setting, which a user may set low to keep that log small.
const RETENTION_SECONDS: i64 = 30 * 24 * 60 * 60;

/// Removes the daily logs of `dir` last changed over 30 days before `now`. Best effort: a folder or
/// file that fails never holds a start up.
pub fn sweep(dir: &Path, now: Timestamp) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if !name.starts_with("kira-") || !name.ends_with(".log") {
            continue;
        }
        let changed = entry
            .metadata()
            .ok()
            .filter(|meta| !meta.is_dir())
            .and_then(|meta| meta.modified().ok())
            .and_then(|at| Timestamp::try_from(at).ok());
        if changed.is_some_and(|at| now.as_second() - at.as_second() > RETENTION_SECONDS) {
            fs::remove_file(entry.path()).ok();
        }
    }
}
