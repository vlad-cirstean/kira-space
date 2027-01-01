//! The service that keeps the open home, and with its database the home's lock, until the others
//! stopped.

use std::sync::Arc;

use kira_service::{Registry, Service};

use crate::Opened;

pub(crate) struct Home {
    _opened: Opened,
}

impl Home {
    pub(crate) fn new(opened: Opened) -> Self {
        Self { _opened: opened }
    }
}

impl Service for Home {
    fn name(&self) -> &'static str {
        "Home"
    }

    fn register(self: Arc<Self>, _: &mut Registry) {}
}
