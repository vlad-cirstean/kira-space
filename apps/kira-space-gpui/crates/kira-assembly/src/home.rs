//! The service that keeps the open home's database, and with it the home's lock, until the others
//! stopped.

use std::sync::Arc;

use kira_service::{Registry, Service};
use kira_svc_secrets::Secrets;

use crate::Db;

pub(crate) struct Home {
    _db: Db,
    /// One per backend, so the key is asked for once.
    _secrets: Arc<Secrets>,
}

impl Home {
    pub(crate) fn new(db: Db, secrets: Arc<Secrets>) -> Self {
        Self {
            _db: db,
            _secrets: secrets,
        }
    }
}

impl Service for Home {
    fn name(&self) -> &'static str {
        "Home"
    }

    fn register(self: Arc<Self>, _: &mut Registry) {}
}
