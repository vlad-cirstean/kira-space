//! `review.db` behind a lazy cell: the file appears on the first request that needs it.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use kira_base::sync::lock;
use kira_service::{Ctx, ServiceError};
use kira_svc_store::{Db, connect, migrate, reclaim, steps};

use crate::error::ReviewError;
use crate::store::sweep;

#[derive(Default)]
struct State {
    db: Option<Db>,
    closed: bool,
}

pub(crate) struct Lazy {
    path: PathBuf,
    state: Mutex<State>,
    opening: tokio::sync::Mutex<()>,
}

/// Opens, upgrades and drops the sessions that went idle while the file was closed.
fn open(path: &Path, now: i64) -> Result<Db, ServiceError> {
    if let Some(folder) = path.parent() {
        kira_svc_store::ensure_layout(folder)?;
    }
    let mut conn = connect(path)?;
    migrate(&mut conn, steps::REVIEW, &|_| {})?;
    let tx = conn.transaction()?;
    let dropped = sweep(&tx, now)?;
    tx.commit()?;
    if dropped > 0 {
        reclaim(&conn)?;
    }
    Ok(Db::new(conn))
}

impl Lazy {
    pub(crate) fn new(path: PathBuf) -> Arc<Self> {
        Arc::new(Self {
            path,
            state: Mutex::default(),
            opening: tokio::sync::Mutex::default(),
        })
    }

    fn known(&self) -> Result<Option<Db>, ReviewError> {
        let state = lock(&self.state);
        if state.closed {
            return Err(ReviewError::StoreClosed);
        }
        Ok(state.db.clone())
    }

    /// The open database, and whether this call opened it. A failed open is not kept: a full disk
    /// passes.
    pub(crate) async fn db(&self, ctx: &Ctx, now: i64) -> Result<(Db, bool), ReviewError> {
        if let Some(db) = self.known()? {
            return Ok((db, false));
        }
        let _opening = self.opening.lock().await;
        if let Some(db) = self.known()? {
            return Ok((db, false));
        }
        let path = self.path.clone();
        let db = ctx.blocking(move || open(&path, now)).await??;
        let mut state = lock(&self.state);
        if state.closed {
            return Err(ReviewError::StoreClosed);
        }
        state.db = Some(db.clone());
        Ok((db, true))
    }

    pub(crate) fn close(&self) {
        let mut state = lock(&self.state);
        state.closed = true;
        state.db = None;
    }
}
