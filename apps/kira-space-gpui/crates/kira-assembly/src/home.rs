//! The service that keeps the open home, and with its database the home's lock, until the others
//! stopped.

use std::sync::Arc;

use kira_service::{Registry, Service};
use kira_svc_secrets::Secrets;

use crate::Opened;

pub(crate) struct Home {
    _opened: Opened,
    /// One per backend, so the key is asked for once.
    _secrets: Arc<Secrets>,
}

impl Home {
    pub(crate) fn new(opened: Opened, secrets: Arc<Secrets>) -> Self {
        Self {
            _opened: opened,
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
