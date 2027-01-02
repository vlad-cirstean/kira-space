//! How many chunks a stream may still send: the app grants one more as it takes one.

use tokio::sync::Semaphore;

/// Far past what an app grants, and far from the semaphore's own limit.
const MOST: usize = 1 << 20;

pub(super) struct Credit(Semaphore);

impl Credit {
    pub(super) fn new() -> Self {
        Self(Semaphore::new(0))
    }

    pub(super) fn grant(&self, chunks: i64) {
        let chunks = usize::try_from(chunks).unwrap_or(0).min(MOST);
        let room = MOST.saturating_sub(self.0.available_permits());
        self.0.add_permits(chunks.min(room));
    }

    /// Waits for one chunk's credit and uses it. The caller ends the wait.
    pub(super) async fn take(&self) {
        // The semaphore is never closed.
        if let Ok(permit) = self.0.acquire().await {
            permit.forget();
        }
    }
}
