use kira_base::sync::{lock, unpoisoned};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

/// A flag that ends a wait at once. Clones share it, and it never resets.
#[derive(Clone, Default)]
pub struct Cancel(Arc<(Mutex<bool>, Condvar)>);

impl Cancel {
    pub fn cancel(&self) {
        let (flag, changed) = &*self.0;
        *lock(flag) = true;
        changed.notify_all();
    }

    pub fn is_cancelled(&self) -> bool {
        *lock(&self.0.0)
    }

    /// Waits for `time` or until cancelled; true when cancelled.
    pub(crate) fn wait(&self, time: Duration) -> bool {
        let (flag, changed) = &*self.0;
        let (cancelled, _) =
            unpoisoned(changed.wait_timeout_while(lock(flag), time, |cancelled| !*cancelled));
        *cancelled
    }
}
