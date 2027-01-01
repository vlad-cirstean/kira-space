//! What the settings ask of the Go program, which owns the database tools.

use kira_service::{BoxFuture, Ctx, ServiceError};
use kira_wire::door;

/// The assembly joins it to the door calls. A lost program answers `E_UNAVAILABLE`.
pub trait Block: Send + Sync + 'static {
    /// `DoorSettings.Check`: whether the exec rules compile.
    fn check<'a>(
        &'a self,
        ctx: &'a Ctx,
        exec: door::ExecSettings,
    ) -> BoxFuture<'a, Result<door::ExecVerdict, ServiceError>>;

    /// `DoorSettings.Changed`.
    fn changed<'a>(
        &'a self,
        ctx: &'a Ctx,
        settings: door::Settings,
    ) -> BoxFuture<'a, Result<(), ServiceError>>;
}
