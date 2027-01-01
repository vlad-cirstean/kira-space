//! For tests of services that read settings: a settings service over a fresh database, with no
//! data program to tell.

use std::error::Error;
use std::sync::Arc;

use kira_service::{BoxFuture, Ctx, ServiceError};
use kira_svc_store::{Db, steps, testkit as store};
use kira_wire::door;

use crate::{Block, SettingsService, load};

struct NoBlock;

impl Block for NoBlock {
    fn check<'a>(
        &'a self,
        _: &'a Ctx,
        _: door::ExecSettings,
    ) -> BoxFuture<'a, Result<door::ExecVerdict, ServiceError>> {
        Box::pin(async { Ok(door::ExecVerdict::default()) })
    }

    fn changed<'a>(
        &'a self,
        _: &'a Ctx,
        _: door::Settings,
    ) -> BoxFuture<'a, Result<(), ServiceError>> {
        Box::pin(async { Ok(()) })
    }
}

/// # Errors
///
/// When the database does not build or read.
pub fn fresh() -> Result<Arc<SettingsService>, Box<dyn Error>> {
    let db = Db::new(store::fresh(steps::KIRA)?);
    let loaded = db.blocking_read(load)?;
    Ok(SettingsService::new(db, loaded, Arc::new(NoBlock)))
}
