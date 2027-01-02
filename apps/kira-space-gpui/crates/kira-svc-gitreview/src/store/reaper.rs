//! Sessions nobody used for [`IDLE_TTL`] go, with their rows.

use std::sync::{Arc, Weak};
use std::time::Duration;

use kira_base::clock::deadline;
use kira_svc_store::Transaction;

use super::Store;
use crate::error::ReviewError;
use crate::sql;

/// A session untouched this long is dropped; coming back later starts clean.
pub const IDLE_TTL: Duration = Duration::from_secs(14 * 24 * 60 * 60);

const SWEEP_EVERY: Duration = Duration::from_secs(60 * 60);

pub(crate) fn sweep(tx: &Transaction<'_>, now: i64) -> rusqlite::Result<usize> {
    let cutoff = now - i64::try_from(IDLE_TTL.as_millis()).unwrap_or(i64::MAX);
    tx.prepare_cached(sql::SWEEP)?.execute([cutoff])
}

/// Sweeps hourly until the store closes or is dropped.
pub(super) fn run(store: &Arc<Store>) {
    let weak: Weak<Store> = Arc::downgrade(store);
    let (ctx, stop) = (store.ctx.clone(), store.stop.clone());
    store.ctx.spawn("review reaper", async move {
        loop {
            tokio::select! {
                () = stop.cancelled() => break,
                () = ctx.cancelled() => break,
                () = tokio::time::sleep_until(deadline(SWEEP_EVERY)) => {}
            }
            let Some(store) = weak.upgrade() else {
                break;
            };
            // No caller waits; the next tick tries again.
            match store.sweep(&ctx).await {
                Ok(_) | Err(ReviewError::StoreClosed) => {}
                Err(error) => tracing::warn!(scope = "review", %error, "sweep failed"),
            }
        }
        Ok(())
    });
}
