//! The change feed of one file root, coalesced.

use std::collections::BTreeSet;
use std::path::Path;
use std::time::Duration;

use kira_files::watch::{Debouncer, Event, Options, Watcher, backend};
use kira_runner_proto::message::{CODE_WATCH_DISABLED, Error, FileChange, FileWatch, FileWatching};
use kira_runner_proto::{ProtoError, read_frame, write_frame};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use crate::files::{self, refusal};
use crate::runtime::Spawner;

/// Events coalesce for this long, and a steady stream still flushes every [`MAX_WAIT`].
const QUIET: Duration = Duration::from_millis(100);
const MAX_WAIT: Duration = Duration::from_millis(500);
/// A larger batch would not fit a frame: it becomes a rescan.
const MAX_PATHS: usize = 2000;

#[derive(Default)]
struct Changes {
    paths: BTreeSet<String>,
    rescan: bool,
}

impl Changes {
    /// False for an event that names nothing below `root`.
    fn add(&mut self, root: &Path, event: &Event) -> bool {
        if event.rescan {
            self.rescan = true;
            return true;
        }
        let Ok(rel) = event.path.strip_prefix(root) else {
            return false;
        };
        if rel.as_os_str().is_empty() {
            return false;
        }
        if self.paths.len() >= MAX_PATHS {
            self.rescan = true;
        } else {
            self.paths.insert(rel.to_string_lossy().into_owned());
        }
        true
    }

    fn take(&mut self) -> Option<FileChange> {
        let Self { paths, rescan } = std::mem::take(self);
        (rescan || !paths.is_empty()).then(|| FileChange {
            paths: if rescan {
                Vec::new()
            } else {
                paths.into_iter().collect()
            },
            rescan,
            ..FileChange::default()
        })
    }
}

/// Blocks for the first walk of the root. The root as the events spell it comes with the watcher.
fn open(request: &FileWatch) -> Result<(Watcher, std::path::PathBuf), Error> {
    let service = files::service(&request.root)?;
    // A `FileWatch` counts listed segments, the watcher counts folders below the root.
    let options = Options {
        max_depth: usize::try_from(request.max_depth)
            .ok()
            .and_then(|depth| depth.checked_sub(1)),
        ..Options::default()
    };
    let watcher = service
        .watch(&[Path::new(".")], options)
        .map_err(|error| refusal(CODE_WATCH_DISABLED, error.to_string()))?;
    let root = service.root().map(Path::to_owned).unwrap_or_default();
    Ok((watcher, root))
}

/// Serves one watch stream: confirms, then sends [`FileChange`] frames until the client closes
/// it. A watch that cannot start answers an error, and the desktop lists on a timer instead.
pub async fn serve<S>(
    mut stream: S,
    request: FileWatch,
    spawner: &Spawner,
    stop: &CancellationToken,
) where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let opened = spawner.blocking(move || open(&request)).await;
    let (mut watcher, root) = match opened {
        Ok(Ok(opened)) => opened,
        Ok(Err(error)) => {
            drop(write_frame(&mut stream, &error.into()).await);
            return;
        }
        Err(_) => return,
    };
    let (mut from, mut to) = tokio::io::split(stream);
    let watching = FileWatching {
        backend: backend().to_owned(),
        ..FileWatching::default()
    };
    if write_frame(&mut to, &watching.into()).await.is_ok() {
        // The client sends nothing more: a read that ends is its close.
        let closed = async {
            loop {
                match read_frame(&mut from).await {
                    Ok(_) | Err(ProtoError::UnknownType(_)) => {}
                    Err(_) => return,
                }
            }
        };
        let (due, mut flush) = mpsc::unbounded_channel();
        let (debouncer, timer) = Debouncer::new(QUIET, MAX_WAIT, move || {
            // A closed channel is a stream that ended.
            due.send(()).ok();
            std::future::ready(())
        });
        let feed = async {
            let mut pending = Changes::default();
            loop {
                tokio::select! {
                    event = watcher.recv() => {
                        let Some(event) = event else { return };
                        if pending.add(&root, &event) {
                            debouncer.schedule();
                        }
                    }
                    Some(()) = flush.recv() => {
                        if let Some(change) = pending.take()
                            && write_frame(&mut to, &change.into()).await.is_err()
                        {
                            return;
                        }
                    }
                }
            }
        };
        tokio::select! {
            () = stop.cancelled() => {}
            () = closed => {}
            () = feed => {}
            () = timer => {}
        }
    }
    // Closing joins the watcher's thread.
    drop(spawner.blocking(move || drop(watcher)).await);
}
