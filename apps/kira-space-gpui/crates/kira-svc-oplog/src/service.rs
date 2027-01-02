//! The log as a service: its start order, what the app calls and what the Go program tells it.

use kira_base::sync::lock;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use kira_base::clock::{Clock, deadline};
use kira_service::{BoxFuture, Ctx, Registry, Service, ServiceError};
use kira_svc_store::Db;
use kira_wire::Empty;
use kira_wire::bridge::{OPS_SERVICE_CANCEL, OPS_SERVICE_RECENT, OpsCancelArgs, OpsRecentArgs};
use kira_wire::door::{DbOpEnded, DbOpStarted, Ids, OpFinish, OpStart};
use kira_wire::door_out::{
    DOOR_CONNECTIONS_REMOVED, DOOR_DB_OPS_ENDED, DOOR_DB_OPS_STARTED, DOOR_OPS_FINISH,
    DOOR_OPS_START,
};
use kira_wire::oplog::Record;
use tokio::sync::oneshot;

use crate::block::{APP_EXITED, Block, PROGRAM_STOPPED, Retention};
use crate::log::{FG_CAPACITY, Log};
use crate::record::category;
use crate::store;
use crate::writer;

const INTERRUPTED: &str = "Kira Space quit while this ran.";
/// How long a stop waits for the rows still to be stored.
const STOP_WAIT: Duration = Duration::from_secs(2);

/// Cancels in the Go program: of the operations it opened, and of the database ones.
pub trait Canceller: Send + Sync + 'static {
    fn cancel(&self, ctx: Ctx, op_id: String) -> BoxFuture<'static, Result<(), ServiceError>>;
}

pub struct OpLogService {
    db: Db,
    log: Log,
    retention: Arc<dyn Retention>,
    canceller: Arc<dyn Canceller>,
    block: Mutex<Block>,
    stored: Mutex<Option<oneshot::Receiver<()>>>,
}

impl OpLogService {
    pub fn new(
        db: Db,
        clock: Arc<dyn Clock>,
        retention: Arc<dyn Retention>,
        canceller: Arc<dyn Canceller>,
    ) -> Arc<Self> {
        Arc::new(Self {
            db,
            log: Log::new(clock),
            retention,
            canceller,
            block: Mutex::default(),
            stored: Mutex::default(),
        })
    }

    /// For the services that record what they run.
    pub fn log(&self) -> &Log {
        &self.log
    }

    /// `DoorDbOps.Started`, in wire order.
    pub fn database_started(&self, event: DbOpStarted) {
        lock(&self.block).database_started(&self.log, event);
    }

    /// `DoorDbOps.Ended`, in wire order.
    pub fn database_ended(&self, event: DbOpEnded) {
        lock(&self.block).database_ended(&self.log, self.retention.as_ref(), event);
    }

    /// `DoorOps.Start`.
    pub fn opened(&self, ctx: &Ctx, start: OpStart) -> Result<(), ServiceError> {
        let (canceller, id, ctx) = (self.canceller.clone(), start.id.clone(), ctx.clone());
        // It runs under the log's lock, so it only starts the call.
        let cancel = move || {
            let (canceller, id, task) = (canceller.clone(), id.clone(), ctx.clone());
            ctx.spawn("cancel operation", async move {
                canceller.cancel(task, id).await
            });
            true
        };
        lock(&self.block).opened(&self.log, start, cancel)
    }

    /// `DoorOps.Finish`.
    pub fn closed(&self, finish: OpFinish) -> Result<(), ServiceError> {
        lock(&self.block).closed(finish)
    }

    /// `DoorConnections.Removed`.
    pub fn connections_removed(&self, removed: Ids) {
        Block::connections_removed(&self.log, removed.ids);
    }

    fn recent(&self, limit: i64) -> Result<Vec<Record>, ServiceError> {
        let limit = usize::try_from(limit)
            .ok()
            .filter(|limit| *limit > 0)
            .ok_or_else(|| ServiceError::contract("limit must be positive"))?;
        Ok(self.log.recent(limit))
    }

    /// Not an error when the operation already finished or cannot be cancelled.
    async fn cancel(&self, ctx: Ctx, op_id: String) -> Result<(), ServiceError> {
        if op_id.is_empty() {
            return Err(ServiceError::required("opId"));
        }
        if self
            .log
            .lookup(&op_id)
            .is_some_and(|record| record.category != category::DB)
        {
            self.log.cancel(&op_id);
            return Ok(());
        }
        self.canceller.cancel(ctx, op_id).await
    }

    /// Each failure costs old rows only.
    async fn settle_rows(&self, ctx: &Ctx) {
        let warn = |what: &str, error: ServiceError| {
            tracing::warn!(scope = "startup", err = error.message, "{what}");
        };
        let reconciled = self.db.write(ctx, |tx| store::reconcile(tx, INTERRUPTED));
        if let Err(error) = reconciled.await {
            warn("op log: reconcile", error);
        }
        let now = ctx.clock().now();
        let at = now.clone();
        if let Err(error) = self.db.write(ctx, move |tx| store::prune(tx, &at)).await {
            warn("op log: prune", error);
        }
        match self
            .db
            .read(ctx, |conn| store::recent(conn, FG_CAPACITY))
            .await
        {
            Ok(records) => self.log.seed(records),
            Err(error) => warn("op log: load", error),
        }
        let days = self.retention.database_days();
        let pruned = self
            .db
            .write(ctx, move |tx| store::prune_db(tx, &now, days));
        if let Err(error) = pruned.await {
            warn("db op prune failed", error);
        }
        // Once the rows are gone, and outside a transaction.
        let reclaimed = self.db.read(ctx, |conn| Ok(kira_svc_store::reclaim(conn)?));
        if let Err(error) = reclaimed.await {
            warn("db reclaim failed", error);
        }
    }
}

impl Service for OpLogService {
    fn name(&self) -> &'static str {
        "OpsService"
    }

    fn register(self: Arc<Self>, to: &mut Registry) {
        to.method(
            OPS_SERVICE_RECENT,
            |service: Arc<Self>, _, (args,): (OpsRecentArgs,)| async move {
                service.recent(args.limit)
            },
        );
        to.method(
            OPS_SERVICE_CANCEL,
            |service: Arc<Self>, ctx: Ctx, (args,): (OpsCancelArgs,)| async move {
                service.cancel(ctx, args.op_id).await
            },
        );
        to.program_lost(|service: Arc<Self>, _, _| async move {
            lock(&service.block).settle_all(&service.log, PROGRAM_STOPPED);
        });
        to.door(
            DOOR_OPS_START,
            |service: Arc<Self>, ctx: Ctx, start: OpStart| async move {
                service.opened(&ctx, start).map(|()| Empty {})
            },
        );
        to.door(
            DOOR_OPS_FINISH,
            |service: Arc<Self>, _, finish: OpFinish| async move {
                service.closed(finish).map(|()| Empty {})
            },
        );
        to.door_channel(
            DOOR_DB_OPS_STARTED,
            |service: Arc<Self>, _, event: DbOpStarted| async move {
                service.database_started(event);
                Ok(())
            },
        );
        to.door_channel(
            DOOR_DB_OPS_ENDED,
            |service: Arc<Self>, _, event: DbOpEnded| async move {
                service.database_ended(event);
                Ok(())
            },
        );
        to.door_channel(
            DOOR_CONNECTIONS_REMOVED,
            |service: Arc<Self>, _, removed: Ids| async move {
                service.connections_removed(removed);
                Ok(())
            },
        );
    }

    fn start(self: Arc<Self>, ctx: Ctx) -> BoxFuture<'static, Result<(), ServiceError>> {
        Box::pin(async move {
            self.log.attach(ctx.events());
            self.settle_rows(&ctx).await;
            if let Some(jobs) = self.log.queue().take() {
                let (done, stored) = oneshot::channel();
                *lock(&self.stored) = Some(stored);
                ctx.spawn_essential(
                    "op log writer",
                    writer::run(self.db.clone(), ctx.clone(), jobs, done),
                );
            }
            let (log, task) = (self.log.clone(), ctx.clone());
            ctx.spawn("op log flush", async move {
                log.run_flush(task).await;
                Ok(())
            });
            Ok(())
        })
    }

    fn stop(self: Arc<Self>) -> BoxFuture<'static, ()> {
        Box::pin(async move {
            lock(&self.block).settle_all(&self.log, APP_EXITED);
            self.log.queue().close();
            let stored = lock(&self.stored).take();
            if let Some(stored) = stored
                && tokio::time::timeout_at(deadline(STOP_WAIT), stored)
                    .await
                    .is_err()
            {
                tracing::warn!(scope = "oplog", "op log rows were not all stored in time");
            }
        })
    }
}
