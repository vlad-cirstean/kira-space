//! A wall clock the test moves.

use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use futures_util::future::BoxFuture;
use jiff::{Timestamp, ZonedDateTime};
use kira_svc_scriptruns::seams::WallTimer;
use tokio::sync::oneshot;

struct Wait {
    due: ZonedDateTime,
    wake: oneshot::Sender<()>,
}

pub(crate) struct FakeClock(Mutex<(ZonedDateTime, Vec<Wait>)>);

impl FakeClock {
    pub(crate) fn at(now: ZonedDateTime) -> Self {
        Self(Mutex::new((now, Vec::new())))
    }

    /// Moves to `to` and ends every wait that is then due.
    pub(crate) fn set(&self, to: ZonedDateTime) {
        let mut state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let now: Timestamp = to.timestamp();
        state.0 = to;
        let waits = std::mem::take(&mut state.1);
        for wait in waits {
            if wait.due.timestamp() <= now {
                // A dropped wait takes no wake.
                wait.wake.send(()).ok();
            } else {
                state.1.push(wait);
            }
        }
    }
}

impl WallTimer for FakeClock {
    fn now(&self) -> ZonedDateTime {
        let state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        state.0.clone()
    }

    fn after(&self, wait: Duration) -> BoxFuture<'static, ()> {
        let (wake, woken) = oneshot::channel();
        let mut state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let due = state
            .0
            .checked_add(wait)
            .unwrap_or_else(|_| state.0.clone());
        state.1.push(Wait { due, wake });
        Box::pin(async move {
            // A clock that is gone ends the wait.
            woken.await.ok();
        })
    }
}
