//! What the operation log takes from outside its own crate.

use kira_service::{BoxFuture, Ctx, ServiceError};
use kira_svc_oplog::{Canceller, Retention};
use kira_wire::door::OpRef;
use kira_wire::door_in::DOOR_OPS_CANCEL;

/// The default of `advanced.opLogRetentionDays`.
pub(crate) struct Days;

impl Retention for Days {
    fn database_days(&self) -> i64 {
        30
    }
}

pub(crate) struct ProgramCancel;

impl Canceller for ProgramCancel {
    fn cancel(&self, ctx: Ctx, op_id: String) -> BoxFuture<'static, Result<(), ServiceError>> {
        Box::pin(async move {
            ctx.door(DOOR_OPS_CANCEL, OpRef { op_id }).await?;
            Ok(())
        })
    }
}
