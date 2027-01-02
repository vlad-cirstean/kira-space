//! `TabsService`: the tabs of a window and what other windows sent it.

use std::collections::HashSet;
use std::sync::{Arc, Mutex, OnceLock, Weak};

use kira_base::ids::new_id;
use kira_base::sync::lock;
use kira_service::{Ctx, Registry, Service, ServiceError};
use kira_svc_store::Db;
use kira_wire::bridge::{
    TABS_SERVICE_CAPABILITIES, TABS_SERVICE_CLOSE_EMPTY_WINDOW, TABS_SERVICE_INBOUND,
    TABS_SERVICE_LIST, TABS_SERVICE_MOVE, TABS_SERVICE_SAVE, TABS_SERVICE_TARGETS, TabCaps,
    TabInbound, TabWindowTarget, TabsMoveArgs, TabsMoveResult,
};
use kira_wire::channels::TABS_INBOUND;
use kira_wire::door::Ids;
use kira_wire::door_in::DOOR_REMOVED_TABS;
use kira_wire::door_out::DOOR_CONNECTIONS_REMOVED;
use kira_wire::model::TabRecord;

use crate::inbox::Inbox;
use crate::kind;
use crate::moves::validate_move;
use crate::tabs::{self, TabMove};
use crate::windowing::{DropAt, MoveTerminals, TabWindows};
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
    /// Weak: the window service holds this one.
    windows: OnceLock<Weak<dyn TabWindows>>,
    terminals: OnceLock<Arc<dyn MoveTerminals>>,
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
            windows: OnceLock::new(),
            terminals: OnceLock::new(),
        })
    }

    /// Tabs that may be open without a row, for a clean-up that takes the rows for the open tabs.
    pub fn private_tabs(&self) -> Vec<String> {
        lock(&self.private).iter().cloned().collect()
    }

    pub fn set_windows(&self, windows: Weak<dyn TabWindows>) {
        // A second one is never made.
        self.windows.set(windows).ok();
    }

    /// Without them a terminal tab does not move.
    pub fn set_terminals(&self, terminals: Arc<dyn MoveTerminals>) {
        // A second one is never made.
        self.terminals.set(terminals).ok();
    }

    fn windows(&self) -> Option<Arc<dyn TabWindows>> {
        self.windows.get()?.upgrade()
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

    /// Moves tabs to another window, which may be a new one: rows in one write, then the tabs are
    /// held for the target.
    async fn relocate(
        &self,
        ctx: &Ctx,
        args: TabsMoveArgs,
    ) -> Result<TabsMoveResult, ServiceError> {
        let windows = self.windows();
        let terminals = self.terminals.get();
        validate_move(&args, terminals.is_some(), windows.is_some())?;
        let Some(windows) = windows else {
            return Err(ServiceError::contract("this build cannot open a window"));
        };
        let source = args.window_key;
        let real = windows.real();
        let known = |key: &str| {
            if real.iter().any(|k| k == key) {
                return Ok(());
            }
            Err(ServiceError::contract(format!("unknown window: {key}")))
        };
        known(&source)?;
        // `None`: a new window, at the bounds or cascaded.
        let (target, bounds) = if !args.target.is_empty() {
            known(&args.target)?;
            (Some(args.target), None)
        } else if args.new_window {
            (None, None)
        } else {
            let Some(drop) = args.drop.filter(|_| windows.drag_out()) else {
                return Err(ServiceError::contract(
                    "window positions are unavailable here: drag-out is off",
                ));
            };
            match windows.drop_at(&source, &drop) {
                DropAt::Source => (Some(source.clone()), None),
                DropAt::Window(key) => (Some(key), None),
                DropAt::Outside(bounds) => (None, Some(bounds)),
            }
        };
        if target.as_deref() == Some(source.as_str()) {
            return Ok(TabsMoveResult {
                window_key: source,
                created: false,
            });
        }
        let mut entries = args.tabs;
        let focus = entries.iter().position(|e| e.tab.active).unwrap_or(0);
        let moves: Vec<TabMove> = entries
            .iter()
            .map(|e| TabMove {
                record: e.tab.clone(),
                persist: !e.incognito && !kind::is_session(&e.tab.kind),
            })
            .collect();
        let incognito = entries.iter().filter(|e| e.incognito);
        lock(&self.private).extend(incognito.map(|e| e.tab.id.clone()));
        let from = source.clone();
        let (target, created) = self
            .db
            .write(ctx, move |tx| {
                let (target, created) = match target {
                    Some(key) => (key, None),
                    None => {
                        let record = windows::append(tx, &new_id(), bounds)?;
                        (record.key.clone(), Some(record))
                    }
                };
                tabs::move_rows(tx, &from, &target, &moves)?;
                Ok((target, created))
            })
            .await?;
        for (at, entry) in entries.iter_mut().enumerate() {
            entry.focus = at == focus;
        }
        for entry in entries {
            if entry.tab.kind == "terminal"
                && let Some(terminals) = terminals
            {
                terminals.reown(&entry.tab.id, &source, &target);
            }
            self.inbox.push(&target, entry);
        }
        let opened = created.is_some();
        match created {
            Some(record) => windows.open(record).await,
            None => {
                ctx.events().emit_to(&target, TABS_INBOUND, ());
                windows.raise(target.clone()).await;
            }
        }
        Ok(TabsMoveResult {
            window_key: target,
            created: opened,
        })
    }

    /// The other live windows, numbered from 1 by stored order.
    fn targets(&self, key: &str) -> Vec<TabWindowTarget> {
        let real = self.windows().map(|w| w.real()).unwrap_or_default();
        (1..)
            .zip(real)
            .filter(|(_, other)| other != key)
            .map(|(number, key)| TabWindowTarget { key, number })
            .collect()
    }

    /// Closes a window with no tab when another one stays.
    async fn close_empty(&self, ctx: &Ctx, key: String) -> Result<bool, ServiceError> {
        let Some(windows) = self.windows() else {
            return Ok(false);
        };
        let real = windows.real();
        if real.len() < 2 || !real.contains(&key) || !self.list(ctx, key.clone()).await?.is_empty()
        {
            return Ok(false);
        }
        Ok(windows.close(key).await)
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
        to.method(
            TABS_SERVICE_MOVE,
            |service: Arc<Self>, ctx, (args,)| async move { service.relocate(&ctx, args).await },
        );
        to.method(
            TABS_SERVICE_TARGETS,
            |service: Arc<Self>, _, (args,)| async move {
                window(&args.window_key)?;
                Ok(service.targets(&args.window_key))
            },
        );
        to.method(
            TABS_SERVICE_CAPABILITIES,
            |service: Arc<Self>, _, _| async move {
                let drag_out = service.windows().is_some_and(|w| w.drag_out());
                Ok(TabCaps { drag_out })
            },
        );
        to.method(
            TABS_SERVICE_CLOSE_EMPTY_WINDOW,
            |service: Arc<Self>, ctx, (args,)| async move {
                window(&args.window_key)?;
                service.close_empty(&ctx, args.window_key).await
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
