//! A wall clock whose timers stall, as over a sleep: they end only when the test says so.

use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use futures_util::future::BoxFuture;
use jiff::ZonedDateTime;
use kira_svc_scriptruns::seams::WallTimer;
use tokio::sync::oneshot;

struct State {
    now: ZonedDateTime,
    waits: Vec<Duration>,
    pending: Vec<oneshot::Sender<()>>,
}

pub(crate) struct StallClock(Mutex<State>);

impl StallClock {
    pub(crate) fn at(now: ZonedDateTime) -> Self {
        Self(Mutex::new(State {
            now,
            waits: Vec::new(),
            pending: Vec::new(),
        }))
    }

    /// The waits asked for, in order.
    pub(crate) fn waits(&self) -> Vec<Duration> {
        let state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        state.waits.clone()
    }

    /// Moves to `now` and ends every pending wait.
    pub(crate) fn wake(&self, now: ZonedDateTime) {
        let mut state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        state.now = now;
        for wake in state.pending.drain(..) {
            // A dropped wait takes no wake.
            wake.send(()).ok();
        }
    }
}

impl WallTimer for StallClock {
    fn now(&self) -> ZonedDateTime {
        let state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        state.now.clone()
    }

    fn after(&self, wait: Duration) -> BoxFuture<'static, ()> {
        let (wake, woken) = oneshot::channel();
        let mut state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        state.waits.push(wait);
        state.pending.push(wake);
        Box::pin(async move {
            // A clock that is gone ends the wait.
            woken.await.ok();
        })
    }
}
