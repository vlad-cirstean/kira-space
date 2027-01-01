//! `TabsService`: the tabs of a window and what other windows sent it.

use std::sync::Arc;

use kira_service::{Ctx, Registry, Service, ServiceError};
use kira_svc_store::Db;
use kira_wire::bridge::{TABS_SERVICE_INBOUND, TABS_SERVICE_LIST, TABS_SERVICE_SAVE, TabInbound};
use kira_wire::door::Ids;
use kira_wire::door_out::DOOR_CONNECTIONS_REMOVED;
use kira_wire::model::TabRecord;

use crate::inbox::Inbox;
use crate::tabs;

pub struct TabsService {
    db: Db,
    inbox: Inbox,
}

fn window(key: &str) -> Result<(), ServiceError> {
    if key.is_empty() {
        return Err(ServiceError::required("windowKey"));
    }
    Ok(())
}

impl TabsService {
    pub fn new(db: Db) -> Arc<Self> {
        Arc::new(Self {
            db,
            inbox: Inbox::default(),
        })
    }

    /// Holds a tab for `window` until it asks.
    pub fn push_inbound(&self, window: &str, tab: TabInbound) {
        self.inbox.push(window, tab);
    }

    /// Drops what a window that closed never pulled.
    pub fn forget_window(&self, window: &str) {
        self.inbox.take_all(window);
    }

    async fn list(&self, ctx: &Ctx, key: String) -> Result<Vec<TabRecord>, ServiceError> {
        window(&key)?;
        self.db.read(ctx, move |conn| tabs::list(conn, &key)).await
    }

    async fn save(
        &self,
        ctx: &Ctx,
        key: String,
        records: Vec<TabRecord>,
    ) -> Result<(), ServiceError> {
        window(&key)?;
        self.db
            .write(ctx, move |tx| tabs::save(tx, &key, &records))
            .await
    }
}

impl Service for TabsService {
    fn name(&self) -> &'static str {
        "tabs"
    }

    fn register(self: Arc<Self>, to: &mut Registry) {
        to.method(
            TABS_SERVICE_LIST,
            |service: Arc<Self>, ctx, (args,)| async move {
                service.list(&ctx, args.window_key).await
            },
        );
        to.method(
            TABS_SERVICE_SAVE,
            |service: Arc<Self>, ctx, (args,)| async move {
                service.save(&ctx, args.window_key, args.tabs).await
            },
        );
        to.method(
            TABS_SERVICE_INBOUND,
            |service: Arc<Self>, _, (args,)| async move {
                window(&args.window_key)?;
                Ok(service.inbox.take_all(&args.window_key))
            },
        );
        to.door_channel(
            DOOR_CONNECTIONS_REMOVED,
            |service: Arc<Self>, ctx, removed: Ids| async move {
                service
                    .db
                    .write(&ctx, move |tx| tabs::forget_connections(tx, removed.ids))
                    .await
            },
        );
    }
}
