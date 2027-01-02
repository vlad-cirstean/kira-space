//! Calls back when a file of one config folder changes.

use std::ffi::OsStr;
use std::future::{Future, ready};
use std::path::{Path, PathBuf};
use std::time::Duration;

use kira_files::Service;
use kira_files::watch::{Debouncer, Event, Options, ServiceWatchError, Watcher};
use tokio::sync::oneshot;
use unicode_normalization::UnicodeNormalization as _;

use crate::docs::DOCS_FILE;

const QUIET: Duration = Duration::from_millis(200);

/// Ends the watch when stopped or dropped.
pub struct FolderWatch {
    stop: oneshot::Sender<()>,
}

impl FolderWatch {
    pub fn stop(self) {
        // Fails once the future is gone, when there is nothing left to stop.
        if self.stop.send(()).is_err() {
            tracing::trace!(scope = "config", "watch already ended");
        }
    }
}

/// Calls `on_change` once per quiet burst when a `*<ext>` file in `dir` is created, written,
/// renamed or removed; `dir` may appear later. The caller spawns the returned future.
pub fn watch_dir<F: FnMut() + Send + 'static>(
    dir: &Path,
    ext: &str,
    mut on_change: F,
) -> Result<
    (
        FolderWatch,
        impl Future<Output = ()> + Send + 'static + use<F>,
    ),
    ServiceWatchError,
> {
    // Events carry clean NFC paths; compare against that spelling.
    let dir: PathBuf = dir.components().collect();
    let parent = dir.parent().unwrap_or(&dir).to_path_buf();
    let spelled: PathBuf = match dir.to_str() {
        Some(text) => text.nfc().collect::<String>().into(),
        None => dir,
    };
    let only = spelled.clone();
    // Depth 1 with only the folder let through: it is added when it appears.
    let options = Options {
        max_depth: Some(1),
        skip_dir: Some(Box::new(move |path: &Path| path != only)),
        ..Options::default()
    };
    let mut watcher: Watcher = Service::host().watch(&[&parent], options)?;
    let (debouncer, run) = Debouncer::new(QUIET, Duration::ZERO, move || {
        on_change();
        ready(())
    });
    let (stop, mut stopped) = oneshot::channel();
    let ext = ext.to_owned();
    let future = async move {
        let mut run = std::pin::pin!(run);
        loop {
            tokio::select! {
                _ = &mut stopped => break,
                event = watcher.recv() => {
                    let Some(event) = event else { break };
                    if relevant(&spelled, &ext, &event) {
                        debouncer.schedule();
                    }
                }
                () = &mut run => return,
            }
        }
        // The debouncer stops before the watcher does.
        tokio::join!(debouncer.stop(), run);
        watcher.close();
    };
    Ok((FolderWatch { stop }, future))
}

/// Whether `event` touches the folder itself or a visible `*<ext>` file in it; a rescan always
/// does.
fn relevant(dir: &Path, ext: &str, event: &Event) -> bool {
    if event.rescan || event.path == dir {
        return true;
    }
    let name = event.path.file_name().and_then(OsStr::to_str).unwrap_or("");
    event.path.parent() == Some(dir) && is_config_name(name, ext)
}

pub(crate) fn is_config_name(name: &str, ext: &str) -> bool {
    name.ends_with(ext) && !name.starts_with('.') && name != DOCS_FILE
}

#[cfg(test)]
mod tests;
