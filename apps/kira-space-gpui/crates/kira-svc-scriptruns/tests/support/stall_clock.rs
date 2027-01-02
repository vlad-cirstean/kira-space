//! The moved clock, keeping the waits asked of it: a jump past them is a timer that stalled over a
//! sleep.

use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use futures_util::future::BoxFuture;
use jiff::ZonedDateTime;
use kira_svc_scriptruns::seams::WallTimer;

use crate::clock::FakeClock;

pub(crate) struct StallClock {
    clock: FakeClock,
    waits: Mutex<Vec<Duration>>,
}

impl StallClock {
    pub(crate) fn at(now: ZonedDateTime) -> Self {
        Self {
            clock: FakeClock::at(now),
            waits: Mutex::default(),
        }
    }

    /// The waits asked for, in order.
    pub(crate) fn waits(&self) -> Vec<Duration> {
        let waits = self.waits.lock().unwrap_or_else(PoisonError::into_inner);
        waits.clone()
    }

    /// Jumps to `now`, which ends every wait that is then due.
    pub(crate) fn wake(&self, now: ZonedDateTime) {
        self.clock.set(now);
    }
}

impl WallTimer for StallClock {
    fn now(&self) -> ZonedDateTime {
        self.clock.now()
    }

    fn after(&self, wait: Duration) -> BoxFuture<'static, ()> {
        let mut waits = self.waits.lock().unwrap_or_else(PoisonError::into_inner);
        waits.push(wait);
        self.clock.after(wait)
    }
}
