//! One listener of a repository. Signals of a kind merge while a delivery is pending, so a slow
//! listener holds back neither the watcher nor another listener.

use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

use kira_service::Ctx;
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;

/// What of a repository changed, delivered in this order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChangeKind {
    Refs,
    Worktree,
    ChangeRequests,
    /// The background fetch stopped, or a stop was lifted.
    AutoFetch,
}

impl ChangeKind {
    const ALL: [Self; 4] = [
        Self::Refs,
        Self::Worktree,
        Self::ChangeRequests,
        Self::AutoFetch,
    ];

    /// The wire's word for it.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Refs => "refsChanged",
            Self::Worktree => "worktreeChanged",
            Self::ChangeRequests => "changeRequestsChanged",
            Self::AutoFetch => "autoFetch.changed",
        }
    }

    fn bit(self) -> u8 {
        1 << self as u8
    }
}

pub(crate) struct Subscriber {
    pending: AtomicU8,
    wake: Notify,
    stop: CancellationToken,
}

impl Subscriber {
    pub(crate) fn start(
        ctx: &Ctx,
        stop: CancellationToken,
        deliver: impl Fn(ChangeKind) + Send + Sync + 'static,
    ) -> Arc<Self> {
        let subscriber = Arc::new(Self {
            pending: AtomicU8::new(0),
            wake: Notify::new(),
            stop,
        });
        let own = subscriber.clone();
        ctx.spawn("git subscriber", async move {
            loop {
                tokio::select! {
                    biased;
                    () = own.stop.cancelled() => return Ok(()),
                    () = own.wake.notified() => {}
                }
                let pending = own.pending.swap(0, Ordering::SeqCst);
                for kind in ChangeKind::ALL {
                    if pending & kind.bit() != 0 && !own.stop.is_cancelled() {
                        deliver(kind);
                    }
                }
            }
        });
        subscriber
    }

    /// Never blocks.
    pub(crate) fn note(&self, kind: ChangeKind) {
        self.pending.fetch_or(kind.bit(), Ordering::SeqCst);
        self.wake.notify_one();
    }

    pub(crate) fn close(&self) {
        self.stop.cancel();
    }
}
