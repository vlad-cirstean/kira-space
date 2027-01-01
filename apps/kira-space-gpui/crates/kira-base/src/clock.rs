//! Wall time, zone, the monotonic instant and the runtime's deadlines. Code outside takes a
//! [`Clock`] or asks [`deadline`], and reads no time itself.

use std::time::Instant;

use jiff::ZonedDateTime;

/// When a wait of at most `wait` from now ends, for the runtime's timers.
pub fn deadline(wait: std::time::Duration) -> tokio::time::Instant {
    tokio::time::Instant::now() + wait
}

pub trait Clock: Send + Sync + 'static {
    fn now(&self) -> ZonedDateTime;

    /// For ages and budgets: a changed system time does not move it.
    fn instant(&self) -> Instant;
}

/// The system's time, in the system's zone.
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> ZonedDateTime {
        ZonedDateTime::now()
    }

    fn instant(&self) -> Instant {
        Instant::now()
    }
}
