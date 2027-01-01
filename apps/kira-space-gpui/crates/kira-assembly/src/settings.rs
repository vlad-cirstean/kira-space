//! What the settings ask of the Go program, over its door.

use kira_service::{BoxFuture, Ctx, ServiceError};
use kira_svc_settings::Block;
use kira_wire::door;
use kira_wire::door_in::{DOOR_SETTINGS_CHANGED, DOOR_SETTINGS_CHECK};

pub(crate) struct ProgramBlock;

impl Block for ProgramBlock {
    fn check<'a>(
        &'a self,
        ctx: &'a Ctx,
        exec: door::ExecSettings,
    ) -> BoxFuture<'a, Result<door::ExecVerdict, ServiceError>> {
        Box::pin(ctx.door(DOOR_SETTINGS_CHECK, exec))
    }

    fn changed<'a>(
        &'a self,
        ctx: &'a Ctx,
        settings: door::Settings,
    ) -> BoxFuture<'a, Result<(), ServiceError>> {
        Box::pin(async move {
            ctx.door(DOOR_SETTINGS_CHANGED, settings).await?;
            Ok(())
        })
    }
}
