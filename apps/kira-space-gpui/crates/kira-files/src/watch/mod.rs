//! The one file watching seam.
//!
//! Roots must be existing folders. Events carry the caller's spelling of a root, never with links
//! resolved, cleaned and NFC; on macOS the root prefix matches whatever the case.
//!
//! A folder below a root is decided once: watched if within `max_depth`, every parent below the
//! root is watched and `skip_dir` says no; the verdict holds until the folder is created, removed,
//! renamed, or a rescan. An event is delivered if its path is a root or its parent is a root or a
//! watched folder, so a skipped folder's own creation still arrives. Links are never followed.
//! Nested roots count for the deepest.
//!
//! A new folder delivers one event for itself; files made before it was watched may raise none,
//! so walk it if its contents matter.
//!
//! Dropped events (the source overflowed, or 1024 wait unread) become one rescan event, sent after
//! the watch is rebuilt for the current tree. Closing is idempotent and joins the watcher's
//! thread; buffered events stay readable.

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use tokio::sync::Notify;

use crate::{FileError, Service};

mod debounce;
mod scope;
mod sink;
mod source;

pub use debounce::Debouncer;
use scope::Scope;
use sink::Sink;
use source::{Message, Notifier, Raw};

/// A hint about a path; operations coalesce, so test with [`Op::has`] and stat the path.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Op(u8);

impl Op {
    pub const CREATE: Self = Self(1);
    pub const WRITE: Self = Self(2);
    pub const REMOVE: Self = Self(4);
    pub const RENAME: Self = Self(8);
    /// Mode, owner, attributes.
    pub const META: Self = Self(16);

    /// Whether any operation of `other` is here.
    pub fn has(self, other: Self) -> bool {
        self.0 & other.0 != 0
    }

    pub fn is_empty(self) -> bool {
        self.0 == 0
    }
}

impl std::ops::BitOr for Op {
    type Output = Self;

    fn bitor(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Event {
    /// Empty on a rescan.
    pub path: PathBuf,
    pub op: Op,
    /// Linux reports it for a creation or a rename only.
    pub dir: bool,
    /// Something changed, unknown what: rescan everything you care about.
    pub rescan: bool,
}

impl Event {
    fn rescan() -> Self {
        Self {
            rescan: true,
            ..Self::default()
        }
    }
}

/// Says whether a folder below a root is left out.
pub type SkipDir = Box<dyn Fn(&Path) -> bool + Send>;

#[derive(Default)]
pub struct Options {
    /// Deepest watched folder below a root (the root is 0); `None` is no limit.
    pub max_depth: Option<usize>,
    /// Gets a folder below a root in the caller's spelling: `true` drops its subtree.
    pub skip_dir: Option<SkipDir>,
    /// How long macOS collects events before it delivers them; Linux ignores it.
    pub latency: Duration,
}

#[derive(Debug)]
pub struct WatchError {
    text: String,
    not_found: bool,
}

impl WatchError {
    /// A root that does not exist.
    pub fn is_not_found(&self) -> bool {
        self.not_found
    }
}

impl fmt::Display for WatchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}

impl std::error::Error for WatchError {}

/// What the watcher's thread and the reader share.
struct Shared {
    sink: Mutex<Sink>,
    ready: Notify,
}

impl Shared {
    fn sink(&self) -> MutexGuard<'_, Sink> {
        self.sink.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

pub struct Watcher {
    shared: Arc<Shared>,
    messages: Sender<Message>,
    thread: Option<JoinHandle<()>>,
}

impl Watcher {
    /// Returns after the first walk, so a change right after it is seen.
    pub fn open(roots: &[PathBuf], options: Options) -> Result<Self, WatchError> {
        let mut scope = Scope::new(roots, options.max_depth, options.skip_dir)?;
        let (messages, inbox) = mpsc::channel();
        let mut notifier = Notifier::start(messages.clone(), &scope.top_roots(), options.latency)?;
        let shared = Arc::new(Shared {
            sink: Mutex::new(Sink::new(sink::CAPACITY)),
            ready: Notify::new(),
        });
        let (ready, walked) = mpsc::channel();
        let output = Arc::clone(&shared);
        let thread = thread::Builder::new()
            .name("files-watch".to_owned())
            .spawn(move || {
                let first = scope.walk_all(&mut notifier);
                let failed = first.is_err();
                if ready.send(first).is_err() || failed {
                    return;
                }
                while let Ok(Message::Notice(notice)) = inbox.recv() {
                    for raw in source::translate(notice) {
                        match raw {
                            Raw::Rescan => {
                                // Rebuild first: the event then covers the current tree.
                                scope.rescan(&mut notifier);
                                output.sink().offer(Event::rescan());
                            }
                            Raw::Path { path, op, dir } => {
                                if let Some(event) = scope.admit(&path, op, dir, &mut notifier) {
                                    output.sink().offer(event);
                                }
                            }
                        }
                        output.ready.notify_one();
                    }
                }
            })
            .map_err(|e| source::start_failed(&e))?;
        let watcher = Self {
            shared,
            messages,
            thread: Some(thread),
        };
        match walked.recv() {
            Ok(result) => result.map(|()| watcher),
            Err(e) => Err(source::start_failed(&e)),
        }
    }

    /// The next event; `None` once closed and drained.
    pub async fn recv(&mut self) -> Option<Event> {
        loop {
            {
                let mut sink = self.shared.sink();
                if let Some(event) = sink.take() {
                    return Some(event);
                }
                if sink.closed() {
                    return None;
                }
            }
            self.shared.ready.notified().await;
        }
    }

    pub fn try_recv(&mut self) -> Option<Event> {
        self.shared.sink().take()
    }

    pub fn close(&mut self) {
        let Some(thread) = self.thread.take() else {
            return;
        };
        self.shared.sink().close();
        // The thread is gone already when this fails.
        if self.messages.send(Message::Close).is_err() {
            tracing::debug!(scope = "fswatch", "watcher thread ended early");
        }
        if thread.join().is_err() {
            tracing::warn!(scope = "fswatch", "watcher thread panicked");
        }
        self.shared.ready.notify_one();
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        self.close();
    }
}

/// The name of the event source, for one log line.
pub fn backend() -> &'static str {
    source::BACKEND
}

impl Service {
    /// Watches the folders named (rule 1 to 3), events carrying the absolute spelling of the
    /// service's root joined with the name.
    pub fn watch(&self, names: &[&Path], options: Options) -> Result<Watcher, ServiceWatchError> {
        let roots = names
            .iter()
            .map(|name| self.path(name))
            .collect::<Result<Vec<_>, _>>()
            .map_err(ServiceWatchError::Name)?;
        Watcher::open(&roots, options).map_err(ServiceWatchError::Watch)
    }
}

#[derive(Debug)]
pub enum ServiceWatchError {
    Name(FileError),
    Watch(WatchError),
}

impl fmt::Display for ServiceWatchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Name(e) => e.fmt(f),
            Self::Watch(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for ServiceWatchError {}

#[cfg(test)]
mod tests;
