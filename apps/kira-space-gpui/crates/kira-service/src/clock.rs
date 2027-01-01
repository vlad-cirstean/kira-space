//! The backend's clock, and the runtime's deadlines.

pub use kira_base::clock::{Clock, SystemClock};

/// When a wait of at most `wait` from now ends, for the runtime's timers.
pub(crate) fn deadline(wait: std::time::Duration) -> tokio::time::Instant {
    tokio::time::Instant::now() + wait
}
