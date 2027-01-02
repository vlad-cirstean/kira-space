//! The one connection of a database. Callers take turns in arrival order.

use std::any::Any;
use std::path::Path;
use std::sync::Arc;

use kira_service::{Ctx, ServiceError};
use rusqlite::{Connection, Transaction, TransactionBehavior};
use tokio::sync::Mutex;

use crate::error::Error;
use crate::migrate::migrate;
use crate::open::connect;
use crate::steps::Step;

struct Inner {
    conn: Connection,
    /// Dropped after the connection: the home's lock outlasts the last write.
    _guard: Option<Box<dyn Any + Send>>,
}

/// Cheap to clone.
#[derive(Clone)]
pub struct Db(Arc<Mutex<Inner>>);

impl Db {
    pub fn new(conn: Connection) -> Self {
        Self::build(conn, None)
    }

    /// [`Db::new`] that holds `guard` as long as the connection.
    pub fn guarded(conn: Connection, guard: impl Send + 'static) -> Self {
        Self::build(conn, Some(Box::new(guard)))
    }

    /// Opens and upgrades a database that needs no backup and no lock of its own. Blocks.
    pub fn open(path: &Path, steps: &[Step]) -> Result<Self, Error> {
        let mut conn = connect(path)?;
        migrate(&mut conn, steps, &|_| {})?;
        Ok(Self::new(conn))
    }

    fn build(conn: Connection, guard: Option<Box<dyn Any + Send>>) -> Self {
        Self(Arc::new(Mutex::new(Inner {
            conn,
            _guard: guard,
        })))
    }

    /// [`Db::read`] for a caller that already runs where it may block. Panics on a thread that
    /// drives the runtime.
    pub fn blocking_read<T>(&self, work: impl FnOnce(&Connection) -> T) -> T {
        work(&self.0.blocking_lock().conn)
    }

    /// [`Db::write`] for a caller that already runs where it may block. Panics on a thread that
    /// drives the runtime.
    pub fn blocking_write<T>(
        &self,
        work: impl FnOnce(&Transaction<'_>) -> Result<T, ServiceError>,
    ) -> Result<T, ServiceError> {
        let mut inner = self.0.blocking_lock();
        let tx = inner
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let out = work(&tx)?;
        tx.commit()?;
        Ok(out)
    }

    /// Runs `work` where it may block. Work that started runs to its end even when the caller is
    /// cancelled.
    pub async fn read<T: Send + 'static>(
        &self,
        ctx: &Ctx,
        work: impl FnOnce(&Connection) -> Result<T, ServiceError> + Send + 'static,
    ) -> Result<T, ServiceError> {
        let inner = self.0.clone().lock_owned().await;
        ctx.blocking(move || work(&inner.conn)).await?
    }

    /// [`Db::read`] in one `BEGIN IMMEDIATE` transaction; an error rolls it back.
    pub async fn write<T: Send + 'static>(
        &self,
        ctx: &Ctx,
        work: impl FnOnce(&Transaction<'_>) -> Result<T, ServiceError> + Send + 'static,
    ) -> Result<T, ServiceError> {
        let mut inner = self.0.clone().lock_owned().await;
        ctx.blocking(move || {
            let tx = inner
                .conn
                .transaction_with_behavior(TransactionBehavior::Immediate)?;
            let out = work(&tx)?;
            tx.commit()?;
            Ok(out)
        })
        .await?
    }
}
