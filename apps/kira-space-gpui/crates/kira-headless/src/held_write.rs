//! A config apply held at one of its file writes, so a test can act while it is under way.

use std::path::Path;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Mutex, PoisonError};

use kira_assembly::{ConfigWrite, HostWrite};
use tokio::sync::oneshot;

struct Armed {
    /// Writes to go, this one counted.
    left: u64,
    reached: oneshot::Sender<String>,
    released: Receiver<()>,
}

/// The test's end of one hold; dropping `release` lets the write go on.
pub(crate) struct Hold {
    pub(crate) reached: Option<oneshot::Receiver<String>>,
    pub(crate) release: Sender<()>,
}

#[derive(Default)]
pub(crate) struct HeldWrite(Mutex<Option<Armed>>);

impl HeldWrite {
    /// Holds the `n`th write from now on, `n` counting from one. Replaces a hold not yet reached.
    pub(crate) fn arm(&self, n: u64) -> Hold {
        let (reached, path) = oneshot::channel();
        let (release, released) = mpsc::channel();
        *self.armed() = Some(Armed {
            left: n,
            reached,
            released,
        });
        Hold {
            reached: Some(path),
            release,
        }
    }

    fn armed(&self) -> std::sync::MutexGuard<'_, Option<Armed>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn due(&self) -> Option<Armed> {
        let mut armed = self.armed();
        let left = &mut armed.as_mut()?.left;
        *left = left.saturating_sub(1);
        if *left > 0 {
            return None;
        }
        armed.take()
    }
}

impl ConfigWrite for HeldWrite {
    fn write(&self, path: &Path, data: &[u8]) -> Result<(), String> {
        if let Some(held) = self.due() {
            // The test may have stopped waiting.
            held.reached.send(path.to_string_lossy().into_owned()).ok();
            // Ends with a release or with the sender dropped.
            held.released.recv().ok();
        }
        HostWrite.write(path, data)
    }
}
