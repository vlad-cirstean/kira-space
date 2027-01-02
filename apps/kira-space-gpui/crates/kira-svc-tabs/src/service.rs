//! `TabsService`: the tabs of a window and what other windows sent it.

use std::collections::HashSet;
use std::sync::{Arc, Mutex};

use kira_base::sync::lock;
use kira_service::{Ctx, Registry, Service, ServiceError};
use kira_svc_store::Db;
use kira_wire::bridge::{TABS_SERVICE_INBOUND, TABS_SERVICE_LIST, TABS_SERVICE_SAVE, TabInbound};
use kira_wire::door::Ids;
use kira_wire::door_in::DOOR_REMOVED_TABS;
use kira_wire::door_out::DOOR_CONNECTIONS_REMOVED;
use kira_wire::model::TabRecord;

use crate::inbox::Inbox;
use crate::tabs;
use crate::windows;

/// Tells the data program, which keeps history per tab. Best effort and after the commit: what is
/// lost, its clean-up at start catches.
fn tell_removed(ctx: &Ctx, ids: Vec<String>) {
    if ids.is_empty() {
        return;
    }
    let ctx = ctx.detached();
    ctx.clone().spawn("removed tabs", async move {
        if let Err(error) = ctx.door(DOOR_REMOVED_TABS, Ids { ids }).await {
            tracing::warn!(
                scope = "storage/tabs",
                code = error.code,
                "removed tabs not told"
            );
        }
        Ok(())
    });
}

pub struct TabsService {
    db: Db,
    inbox: Inbox,
    /// The tabs the last save that named each kept private, since this run began.
    private: Mutex<HashSet<String>>,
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
            private: Mutex::default(),
        })
    }

    /// Tabs that may be open without a row, for a clean-up that takes the rows for the open tabs.
    pub fn private_tabs(&self) -> Vec<String> {
        lock(&self.private).iter().cloned().collect()
    }

    /// Deletes the row of `window` and its tabs, and tells the data program which tabs went.
    pub async fn delete_window(&self, ctx: &Ctx, window: String) -> Result<(), ServiceError> {
        let ids = self
            .db
            .write(ctx, move |tx| {
                let ids = tabs::list(tx, &window)?.into_iter().map(|tab| tab.id);
                let ids: Vec<String> = ids.collect();
                windows::delete(tx, &window)?;
                Ok(ids)
            })
            .await?;
        // A private tab's row is left only where the save that made it private failed.
        let private = self.private_tabs();
        let ids = ids.into_iter().filter(|id| !private.contains(id)).collect();
        tell_removed(ctx, ids);
        Ok(())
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
        private: Vec<String>,
    ) -> Result<(), ServiceError> {
        window(&key)?;
        {
            let mut known = lock(&self.private);
            for record in &records {
                known.remove(&record.id);
            }
            known.extend(private.iter().cloned());
        }
        let removed = self
            .db
            .write(ctx, move |tx| tabs::save(tx, &key, &records, &private))
            .await?;
        tell_removed(ctx, removed);
        Ok(())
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
                service
                    .save(&ctx, args.window_key, args.tabs, args.private_ids)
                    .await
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
