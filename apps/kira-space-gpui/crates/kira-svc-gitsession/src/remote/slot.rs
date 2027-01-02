//! At most one remote operation of a repository runs; another is refused, not queued.

use std::sync::Mutex;

use kira_base::sync::lock;
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;

struct Claim {
    /// Whether the user may cancel the phase that runs now.
    killable: bool,
    cancel: CancellationToken,
}

#[derive(Default)]
pub(crate) struct Slot {
    claim: Mutex<Option<Claim>>,
    freed: Notify,
}

/// The slot until dropped.
pub(crate) struct Claimed<'a>(&'a Slot);

impl Drop for Claimed<'_> {
    fn drop(&mut self) {
        *lock(&self.0.claim) = None;
        self.0.freed.notify_waiters();
    }
}

impl Slot {
    pub(crate) fn claim(&self, cancel: CancellationToken) -> Option<Claimed<'_>> {
        let mut claim = lock(&self.claim);
        if claim.is_some() {
            return None;
        }
        *claim = Some(Claim {
            killable: false,
            cancel,
        });
        Some(Claimed(self))
    }

    /// Waits until no operation holds the slot.
    pub(crate) async fn idle(&self) {
        loop {
            // Armed before the look, so a release in between is not missed.
            let mut freed = std::pin::pin!(self.freed.notified());
            freed.as_mut().enable();
            if lock(&self.claim).is_none() {
                return;
            }
            freed.await;
        }
    }

    pub(crate) fn set_killable(&self, killable: bool) {
        if let Some(claim) = lock(&self.claim).as_mut() {
            claim.killable = killable;
        }
    }

    /// False when nothing runs or the running phase may not be cancelled.
    pub(crate) fn try_cancel(&self) -> bool {
        let claim = lock(&self.claim);
        let Some(claim) = claim.as_ref().filter(|claim| claim.killable) else {
            return false;
        };
        claim.cancel.cancel();
        true
    }

    /// Teardown's cancel, of any phase.
    pub(crate) fn force_cancel(&self) {
        if let Some(claim) = lock(&self.claim).as_ref() {
            claim.cancel.cancel();
        }
    }
}
