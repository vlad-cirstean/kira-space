//! Wall time, zone, the monotonic instant and the runtime's deadlines. Code outside takes a
//! [`Clock`] or asks [`deadline`], and reads no time itself.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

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

/// The system's time, with an instant only [`ManualClock::advance`] moves: for tests of ages.
pub struct ManualClock(Mutex<Instant>);

impl ManualClock {
    pub fn new() -> Arc<Self> {
        Arc::new(Self(Mutex::new(SystemClock.instant())))
    }

    pub fn advance(&self, by: Duration) {
        *crate::sync::lock(&self.0) += by;
    }
}

impl Clock for ManualClock {
    fn now(&self) -> ZonedDateTime {
        SystemClock.now()
    }

    fn instant(&self) -> Instant {
        *crate::sync::lock(&self.0)
    }
}
