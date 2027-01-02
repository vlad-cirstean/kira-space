//! Starts the data program: on the backend's start and again after each restart, it sends
//! `DoorLife.Start` with the home, the storage key and the agent texts. The first start is followed
//! by the clean-up of links between the two database files.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use kira_backend::relay::{Policy, Relay};
use kira_backend::{StartError, StartOptions};
use kira_base::sync::lock;
use kira_service::{BoxFuture, Ctx, Doors, Loss, Registry, Service, ServiceError, Upstream};
use kira_svc_secrets::{Secrets, unread_status};
use kira_wire::Secret;
use kira_wire::door::{LifeStart, StoreStatus};
use kira_wire::door_in::DOOR_LIFE_START;
use tokio::sync::watch;
use tokio_util::sync::CancellationToken;

use crate::cleanup::Cleanup;
use crate::texts::{Feed, TextFeed};

/// Starts the data program at `program`, of this `version`, behind a relay that starts it again
/// when it dies. `doors` answers its calls. Nothing asks it to exit, so every end but ours is a
/// crash.
pub fn data_program(
    program: PathBuf,
    version: String,
    doors: &Doors,
) -> Result<Upstream, StartError> {
    let doors = doors.clone();
    let start = move || {
        let mut options = StartOptions::new(program.clone(), version.clone());
        options.doors = Some(Arc::new(doors.clone()));
        kira_backend::start(options)
    };
    let first = start()?;
    let exiting = Arc::new(AtomicBool::new(false));
    let relay = Relay::new(first, exiting, Policy::default(), start)?;
    Ok(Upstream::new(Arc::new(relay)))
}

/// One start on its way to the program.
struct Attempt {
    stop: CancellationToken,
    /// Its `Start` was issued: it may be at the newest program already.
    issued: Arc<AtomicBool>,
}

/// The attempts that still matter. A newer one ends those that wait for the key. One whose call is
/// issued stays: the relay may have swapped before the loss was heard, and cancelling a `Start` the
/// new program runs leaves that program failed for good.
#[derive(Default)]
struct Starts(Mutex<Vec<Attempt>>);

impl Starts {
    fn begin(&self, stop: CancellationToken) -> Arc<AtomicBool> {
        let issued = Arc::new(AtomicBool::new(false));
        let mut attempts = lock(&self.0);
        attempts.retain(|before| {
            let keep = before.issued.load(Ordering::SeqCst);
            if !keep {
                before.stop.cancel();
            }
            keep
        });
        attempts.push(Attempt {
            stop,
            issued: issued.clone(),
        });
        issued
    }

    /// Marks the call as issued; `false` when the attempt ended meanwhile.
    fn issue(&self, stop: &CancellationToken, issued: &AtomicBool) -> bool {
        let _attempts = lock(&self.0);
        let live = !stop.is_cancelled();
        issued.store(live, Ordering::SeqCst);
        live
    }

    fn cancel_all(&self) {
        for attempt in lock(&self.0).drain(..) {
            attempt.stop.cancel();
        }
    }
}

pub(crate) struct DataProgram {
    home: String,
    secrets: Arc<Secrets>,
    cleanup: Cleanup,
    /// Set when the app's windows outlived this backend or its program: tabs whose save failed may
    /// be open without a row.
    restarted: AtomicBool,
    starts: Starts,
    texts: TextFeed,
    /// Where the program's Go version goes, for the app info.
    go: watch::Sender<String>,
}

impl DataProgram {
    pub(crate) fn new(
        home: &Path,
        secrets: Arc<Secrets>,
        texts: TextFeed,
        cleanup: Cleanup,
        restarted: bool,
        go: watch::Sender<String>,
    ) -> Arc<Self> {
        Arc::new(Self {
            home: home.to_string_lossy().into_owned(),
            secrets,
            cleanup,
            restarted: AtomicBool::new(restarted),
            starts: Starts::default(),
            texts,
            go,
        })
    }

    fn cancel_all(&self) {
        self.starts.cancel_all();
        self.texts.end();
    }

    /// Never awaited: the key's place may wait on a person, and the backend serves meanwhile.
    fn begin(self: &Arc<Self>, ctx: &Ctx) {
        let (ctx, stop) = ctx.detached().cancellable();
        let issued = self.starts.begin(stop.clone());
        let feed = self.texts.begin();
        let program = self.clone();
        ctx.clone().spawn("data program start", async move {
            program.send(ctx, stop, issued, feed).await
        });
    }

    /// A start that fails is not repeated: later calls get the program's own answer.
    async fn send(
        &self,
        ctx: Ctx,
        stop: CancellationToken,
        issued: Arc<AtomicBool>,
        mut feed: Feed,
    ) -> Result<(), ServiceError> {
        // A store that cannot be read still starts the program, which then works without secrets.
        let read = async {
            let status = self.secrets.status(&ctx).await?;
            Ok::<_, ServiceError>((status, self.secrets.wire_key(&ctx).await?))
        };
        let (status, key) = read.await.unwrap_or_else(|error| {
            tracing::warn!(scope = "program", code = error.code, "storage key not read");
            (unread_status(), Secret::default())
        });
        let start = LifeStart {
            home: self.home.clone(),
            key,
            texts: feed.first(),
            store: StoreStatus {
                available: status.available,
                backend: status.backend,
                insecure_fallback: status.insecure_fallback,
                reason: status.reason,
            },
        };
        if !self.starts.issue(&stop, &issued) {
            return Ok(());
        }
        match ctx.door(DOOR_LIFE_START, start).await {
            Ok(started) => {
                self.go.send_replace(started.go);
                feed.follow(&ctx);
                // Once per run of the app, before its tabs can differ from their rows. The next
                // launch catches a message lost meanwhile.
                if self.restarted.load(Ordering::SeqCst) {
                    tracing::info!(scope = "program", "clean-up left to the next launch");
                } else if let Err(error) = self.cleanup.run(&ctx).await
                    && !ctx.is_cancelled()
                {
                    tracing::warn!(scope = "program", code = error.code, "clean-up not done");
                }
                Ok(())
            }
            // Only the code: the text may quote what was sent.
            Err(error) if !ctx.is_cancelled() => {
                tracing::error!(
                    scope = "program",
                    code = error.code,
                    "the data program did not start"
                );
                Ok(())
            }
            Err(_) => Ok(()),
        }
    }
}

impl Service for DataProgram {
    fn name(&self) -> &'static str {
        "DataProgram"
    }

    fn register(self: Arc<Self>, to: &mut Registry) {
        to.program_lost(|program: Arc<Self>, ctx, loss| async move {
            match loss {
                Loss::Restarted => {
                    program.restarted.store(true, Ordering::SeqCst);
                    program.begin(&ctx);
                }
                Loss::GaveUp => program.cancel_all(),
            }
        });
    }

    fn start(self: Arc<Self>, ctx: Ctx) -> BoxFuture<'static, Result<(), ServiceError>> {
        Box::pin(async move {
            self.begin(&ctx);
            Ok(())
        })
    }

    fn stop(self: Arc<Self>) -> BoxFuture<'static, ()> {
        Box::pin(async move { self.cancel_all() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_newer_start_ends_only_what_was_not_issued() {
        let starts = Starts::default();
        let (waiting, issued, newest) = (
            CancellationToken::new(),
            CancellationToken::new(),
            CancellationToken::new(),
        );
        let flag = starts.begin(issued.clone());
        assert!(starts.issue(&issued, &flag));
        let late = starts.begin(waiting.clone());
        let last = starts.begin(newest.clone());
        assert!(!issued.is_cancelled());
        assert!(waiting.is_cancelled());
        assert!(!starts.issue(&waiting, &late));
        assert!(starts.issue(&newest, &last));

        starts.cancel_all();
        assert!(issued.is_cancelled() && newest.is_cancelled());
    }
}
