//! Wall time, zone and the monotonic instant. Code outside takes a [`Clock`] and reads no time
//! itself.

use std::time::Instant;

use jiff::ZonedDateTime;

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
