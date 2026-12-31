//! Wall time and zone of the backend. Nothing else here reads the system's time.

use jiff::ZonedDateTime;

pub trait Clock: Send + Sync + 'static {
    fn now(&self) -> ZonedDateTime;
}

/// The system's time, in the system's zone.
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> ZonedDateTime {
        ZonedDateTime::now()
    }
}

/// When a wait of at most `wait` from now ends, for the runtime's timers.
pub(crate) fn deadline(wait: std::time::Duration) -> tokio::time::Instant {
    tokio::time::Instant::now() + wait
}
