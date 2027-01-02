//! After each start of the data program: drops what either file keeps for a row of the other that
//! is gone, in case the message about it was lost.

use std::sync::Arc;

use kira_service::{Ctx, ServiceError};
use kira_svc_oplog::OpLogService;
use kira_svc_store::Db;
use kira_wire::door::{Ids, LiveRefs};
use kira_wire::door_in::DOOR_LIFE_RECONCILE;

pub(crate) struct Cleanup {
    pub(crate) db: Db,
    pub(crate) oplog: Arc<OpLogService>,
}

impl Cleanup {
    /// Drops only ids read before the program was asked, so a row made meanwhile stays. Nothing
    /// is sent unless every list was read: an empty one would delete everything.
    pub(crate) async fn run(&self, ctx: &Ctx) -> Result<(), ServiceError> {
        let (candidates, live) = self
            .db
            .read(ctx, |conn| {
                let mut connections = kira_svc_tabs::connection_ids(conn)?;
                connections.extend(kira_svc_oplog::connection_ids(conn)?);
                connections.sort_unstable();
                connections.dedup();
                let live = LiveRefs {
                    tab_ids: kira_svc_tabs::tab_ids(conn)?,
                    task_ids: kira_svc_store::task_ids(conn)?,
                };
                Ok((connections, live))
            })
            .await?;
        let mut gone = candidates;
        let known = ctx.door(DOOR_LIFE_RECONCILE, live).await?.connection_ids;
        gone.retain(|id| !known.contains(id));
        if gone.is_empty() {
            return Ok(());
        }
        let ids = gone.clone();
        self.db
            .write(ctx, move |tx| kira_svc_tabs::forget_connections(tx, ids))
            .await?;
        self.oplog.connections_removed(Ids { ids: gone });
        Ok(())
    }
}
