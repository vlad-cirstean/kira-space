//! What the host calls, the window and the main loop tell each other about how the app ends.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8};

#[derive(Clone, Default)]
pub(crate) struct Lifecycle {
    /// The backend asked to exit: its process ending next is expected.
    pub(crate) exiting: Arc<AtomicBool>,
    /// The exit code the process ends with; 0 until something fails.
    pub(crate) code: Arc<AtomicU8>,
}
