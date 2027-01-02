//! Bounds of a window, written once it stopped moving.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use kira_base::sync::lock;
use kira_files::watch::Debouncer;
use kira_service::Ctx;
use kira_svc_store::Db;
use kira_svc_tabs::windows;
use kira_wire::appstorage::WindowBounds;

const QUIET: Duration = Duration::from_millis(300);

/// The last bounds not written yet.
type Pending = Arc<Mutex<Option<WindowBounds>>>;

pub(crate) struct Bounds {
    pending: Pending,
    debouncer: Debouncer,
}

async fn write(ctx: &Ctx, db: &Db, key: &str, pending: &Pending) {
    let Some(bounds) = lock(pending).take() else {
        return;
    };
    let row = key.to_owned();
    let written = db
        .write(ctx, move |tx| windows::set_bounds(tx, &row, &bounds))
        .await;
    if let Err(error) = written {
        tracing::warn!(scope = "window", key, error = %error.message, "persist window bounds failed");
    }
}

impl Bounds {
    pub(crate) fn new(ctx: &Ctx, db: Db, key: String) -> Self {
        let pending = Pending::default();
        let (writes, held, owner) = (pending.clone(), db, ctx.detached());
        let (debouncer, work) = Debouncer::new(QUIET, Duration::ZERO, move || {
            let (ctx, db, key, pending) =
                (owner.clone(), held.clone(), key.clone(), writes.clone());
            async move { write(&ctx, &db, &key, &pending).await }
        });
        ctx.spawn("window bounds", async move {
            work.await;
            Ok(())
        });
        Self { pending, debouncer }
    }

    pub(crate) fn moved(&self, bounds: WindowBounds) {
        *lock(&self.pending) = Some(bounds);
        self.debouncer.schedule();
    }

    /// Stops the wait and writes what is pending.
    pub(crate) async fn finish(self, ctx: &Ctx, db: &Db, key: &str) {
        self.debouncer.stop().await;
        write(ctx, db, key, &self.pending).await;
    }
}
