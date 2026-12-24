//! What the host calls, the window and the main loop tell each other about how the app ends.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

#[derive(Clone, Default)]
pub(crate) struct Lifecycle {
    /// The backend asked to exit: its process ending next is expected.
    pub(crate) exiting: Arc<AtomicBool>,
    /// The exit code the process ends with; 0 until something fails.
    pub(crate) code: Arc<AtomicU8>,
}

impl Lifecycle {
    /// Whether the app may end without asking: the backend said so, or the user did once it was
    /// gone.
    pub(crate) fn may_end(&self) -> bool {
        self.exiting.load(Ordering::SeqCst)
    }

    /// The backend is gone for good.
    pub(crate) fn failed(&self) -> bool {
        self.code.load(Ordering::SeqCst) != 0
    }
}

/// macOS ends the process inside the run loop, so a failure's exit code is set from a quit handler.
/// Elsewhere `main` returns it.
pub(crate) fn exit_inside_loop(code: u8) {
    if cfg!(target_os = "macos") && code != 0 {
        std::process::exit(code.into());
    }
}
