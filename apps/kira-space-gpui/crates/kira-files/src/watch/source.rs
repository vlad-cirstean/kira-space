//! The event source: inotify on Linux, FSEvents on macOS, both through `notify`.

use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::time::Duration;

use notify::event::{EventKind, ModifyKind, RenameMode};
use notify::{Config, EventKindMask, RecommendedWatcher, RecursiveMode, Watcher as _};

use super::{Op, WatchError};

pub(super) const BACKEND: &str = if cfg!(target_os = "macos") {
    "fsevents"
} else {
    "inotify"
};

/// FSEvents watches whole trees through one stream; inotify one folder each, added by the scope.
const RECURSIVE: bool = cfg!(target_os = "macos");

pub(super) enum Message {
    Notice(notify::Result<notify::Event>),
    Close,
}

/// One thing the source saw.
pub(super) enum Raw {
    Rescan,
    Path { path: PathBuf, op: Op, dir: bool },
}

/// Adds and drops the folders the scope decides on.
pub(super) trait Folders {
    fn add(&mut self, dir: &Path) -> std::io::Result<()>;
    fn remove(&mut self, dir: &Path);
}

pub(super) struct Notifier(RecommendedWatcher);

pub(super) fn start_failed(e: &dyn std::fmt::Display) -> WatchError {
    WatchError {
        text: format!("fswatch: start {BACKEND}: {e}"),
        not_found: false,
    }
}

fn io_of(e: notify::Error) -> std::io::Error {
    match e.kind {
        notify::ErrorKind::Io(source) => source,
        notify::ErrorKind::PathNotFound => std::io::ErrorKind::NotFound.into(),
        other => std::io::Error::other(format!("{other:?}")),
    }
}

impl Notifier {
    /// The handler only queues: calling back into the watcher from it waits for itself.
    pub(super) fn start(
        messages: Sender<Message>,
        roots: &[PathBuf],
        latency: Duration,
    ) -> Result<Self, WatchError> {
        let config = Config::default()
            .with_follow_symlinks(false)
            .with_event_kinds(EventKindMask::CORE)
            .with_fsevent_latency(latency);
        let handler = move |notice| {
            // Fails only while the watcher's thread is gone.
            if messages.send(Message::Notice(notice)).is_err() {
                tracing::trace!(scope = "fswatch", "event after close");
            }
        };
        let mut watcher = RecommendedWatcher::new(handler, config).map_err(|e| start_failed(&e))?;
        if RECURSIVE {
            for root in roots {
                watcher
                    .watch(root, RecursiveMode::Recursive)
                    .map_err(|e| start_failed(&e))?;
            }
        }
        Ok(Self(watcher))
    }
}

impl Folders for Notifier {
    fn add(&mut self, dir: &Path) -> std::io::Result<()> {
        if RECURSIVE {
            return Ok(());
        }
        self.0
            .watch(dir, RecursiveMode::NonRecursive)
            .map_err(io_of)
    }

    fn remove(&mut self, dir: &Path) {
        if RECURSIVE {
            return;
        }
        // The kernel may have dropped it already: a renamed folder keeps its inotify watch.
        if let Err(e) = self.0.unwatch(dir) {
            tracing::trace!(scope = "fswatch", error = %e, "unwatch");
        }
    }
}

fn op_of(kind: EventKind) -> Op {
    match kind {
        EventKind::Create(_) => Op::CREATE,
        EventKind::Remove(_) => Op::REMOVE,
        // What moved in is new here. The pair of both names repeats the two single ones.
        EventKind::Modify(ModifyKind::Name(RenameMode::To)) => Op::CREATE,
        EventKind::Modify(ModifyKind::Name(RenameMode::Both)) => Op::default(),
        EventKind::Modify(ModifyKind::Name(_)) => Op::RENAME,
        EventKind::Modify(ModifyKind::Metadata(_)) => Op::META,
        EventKind::Modify(_) => Op::WRITE,
        EventKind::Any | EventKind::Access(_) | EventKind::Other => Op::default(),
    }
}

pub(super) fn translate(notice: notify::Result<notify::Event>) -> Vec<Raw> {
    let event = match notice {
        Ok(event) => event,
        Err(e) => {
            tracing::warn!(scope = "fswatch", error = %e, "watcher error");
            return Vec::new();
        }
    };
    // Overflow and coalescing carry the flag; a moved or mounted-over root only says so.
    if event.need_rescan() || matches!(event.info(), Some("root changed" | "mount")) {
        return vec![Raw::Rescan];
    }
    let op = op_of(event.kind);
    if op.is_empty() {
        return Vec::new();
    }
    let folder = matches!(
        event.kind,
        EventKind::Create(notify::event::CreateKind::Folder)
            | EventKind::Remove(notify::event::RemoveKind::Folder)
    );
    event
        .paths
        .into_iter()
        .map(|path| {
            // Linux says so for a creation or a rename only, as Go does.
            let dir = if cfg!(target_os = "macos") && folder {
                true
            } else {
                op.has(Op::CREATE | Op::RENAME)
                    && std::fs::symlink_metadata(&path).is_ok_and(|meta| meta.is_dir())
            };
            Raw::Path { path, op, dir }
        })
        .collect()
}
