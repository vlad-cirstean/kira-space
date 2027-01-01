//! Watches one repository's git folders and reports what changed, debounced.

use std::future::Future;
use std::os::unix::ffi::{OsStrExt as _, OsStringExt as _};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use kira_files::Service;
use kira_files::watch::{Debouncer, Options, ServiceWatchError, backend};
use kira_git_porcelain::path::clean_nfc;
use tokio::sync::mpsc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signal {
    RefsChanged,
    WorktreeChanged,
}

/// A leading window: the signal goes out this long after the first event, so a running
/// `git fetch --prune` cannot hold it back.
const WINDOW: Duration = Duration::from_millis(200);

/// Names, `.lock` cut, that mean "refs changed" directly in the common or the git folder. A hand
/// edit of `config` is the one way to change a stack from outside, and is rare.
const REF_NAMES: [&str; 11] = [
    "HEAD",
    "packed-refs",
    "FETCH_HEAD",
    "MERGE_HEAD",
    "rebase-merge",
    "rebase-apply",
    "CHERRY_PICK_HEAD",
    "REVERT_HEAD",
    "BISECT_LOG",
    "sequencer",
    "config",
];

/// The two folders in form C, so that an event path of another form still matches.
struct Folders {
    common: PathBuf,
    git: PathBuf,
}

fn composed(path: &Path) -> PathBuf {
    let bytes: Vec<u8> = clean_nfc(path.as_os_str().as_bytes()).into();
    std::ffi::OsString::from_vec(bytes).into()
}

impl Folders {
    fn new(common: &Path, git: &Path) -> Self {
        Self {
            common: composed(common),
            git: composed(git),
        }
    }

    fn classify(&self, path: &Path) -> Option<Signal> {
        let path = composed(path);
        let below = |name: &str| path.starts_with(self.common.join(name));
        if below("refs") || below("reftable") {
            return Some(Signal::RefsChanged);
        }
        let dir = path.parent()?;
        let name = strip_lock(path.file_name()?.as_bytes());
        if name == b"index" && dir == self.git {
            return Some(Signal::WorktreeChanged);
        }
        let named = REF_NAMES.iter().any(|known| known.as_bytes() == name)
            && (dir == self.common || dir == self.git);
        // A detached `worktree add` or `remove` writes only below `worktrees/<name>`.
        (named || below("worktrees")).then_some(Signal::RefsChanged)
    }

    /// Whether an event raises refs, the worktree, or both.
    fn marks(&self, path: &Path, rescan: bool) -> (bool, bool) {
        if rescan {
            return (true, true);
        }
        match self.classify(path) {
            Some(Signal::RefsChanged) => (true, false),
            Some(Signal::WorktreeChanged) => (false, true),
            None => (false, false),
        }
    }
}

/// git writes by renaming `<name>.lock`, and the rename's source event names the lock.
fn strip_lock(name: &[u8]) -> &[u8] {
    name.strip_suffix(b".lock").unwrap_or(name)
}

/// Whether the folder at `path` is left out: only the refs, reftable and linked worktree parts of
/// the common folder are walked.
fn skipped(common: &Path, git: &Path, path: &Path) -> bool {
    if git != common && path.starts_with(git) {
        return true;
    }
    let Ok(relative) = path.strip_prefix(common) else {
        return true;
    };
    let mut parts = relative.iter().map(|part| part.as_bytes());
    match (parts.next(), parts.next(), parts.next()) {
        (Some(b"refs"), ..) | (Some(b"reftable" | b"worktrees"), None, _) => false,
        // A linked worktree's own folder, and its `reftable`.
        (Some(b"worktrees"), Some(_), None) => false,
        (Some(b"worktrees"), Some(_), Some(part)) => part != b"reftable" || parts.next().is_some(),
        _ => true,
    }
}

/// Watches `common_dir`'s top, `refs`, `reftable` and `worktrees`, and the top of `git_dir` when
/// it differs. The caller spawns the future, which ends once the receiver is dropped.
pub fn watch(
    common_dir: &Path,
    git_dir: &Path,
) -> Result<
    (
        mpsc::Receiver<Signal>,
        impl Future<Output = ()> + Send + use<>,
    ),
    ServiceWatchError,
> {
    let folders = Folders::new(common_dir, git_dir);
    let (common, git) = (folders.common.clone(), folders.git.clone());
    let mut roots = vec![common_dir];
    if git != common {
        roots.push(git_dir);
    }
    let options = Options {
        max_depth: None,
        skip_dir: Some(Box::new(move |path| {
            skipped(&common, &git, &composed(path))
        })),
        ..Options::default()
    };
    let mut watcher = Service::host().watch(&roots, options)?;
    tracing::info!(
        scope = "watcher",
        backend = backend(),
        paths = ?roots,
        "gitclient: repo watcher started"
    );

    let (signals, receiver) = mpsc::channel(2);
    let pending = Arc::new((AtomicBool::new(false), AtomicBool::new(false)));
    let out = signals.clone();
    let raised = pending.clone();
    let (debouncer, debounced) = Debouncer::new(WINDOW, WINDOW, move || {
        let (out, raised) = (out.clone(), raised.clone());
        async move {
            let refs = raised.0.swap(false, Ordering::SeqCst);
            let worktree = raised.1.swap(false, Ordering::SeqCst);
            let due = [
                (refs, Signal::RefsChanged),
                (worktree, Signal::WorktreeChanged),
            ];
            for (_, signal) in due.into_iter().filter(|(raised, _)| *raised) {
                // Fails once the receiver is gone, which ends the watch.
                if out.send(signal).await.is_err() {
                    break;
                }
            }
        }
    });
    let follow = async move {
        loop {
            let event = tokio::select! {
                () = signals.closed() => break,
                event = watcher.recv() => event,
            };
            let Some(event) = event else { break };
            let (refs, worktree) = folders.marks(&event.path, event.rescan);
            pending.0.fetch_or(refs, Ordering::SeqCst);
            pending.1.fetch_or(worktree, Ordering::SeqCst);
            // The cap equals the quiet time, so later events do not move the window.
            if refs || worktree {
                debouncer.schedule();
            }
        }
        debouncer.stop().await;
        watcher.close();
    };
    Ok((receiver, async move {
        tokio::join!(follow, debounced);
    }))
}

#[cfg(test)]
mod tests;
