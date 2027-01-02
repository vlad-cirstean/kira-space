//! Saved connections and their state.

pub mod mcp;
pub mod paste;

use std::collections::{HashMap, HashSet};

use gpui::{App, Context, Entity, Subscription, Task};
use kira_backend::CallError;
use kira_core::stores::Shared;
use kira_query::{client, hub};
use kira_wire::bridge::{
    CONNECTIONS_SERVICE_CONNECT, CONNECTIONS_SERVICE_DELETE, CONNECTIONS_SERVICE_DISCONNECT,
    CONNECTIONS_SERVICE_DUPLICATE, CONNECTIONS_SERVICE_LIST, CONNECTIONS_SERVICE_REORDER,
    CONNECTIONS_SERVICE_SECRETS_STATUS, CONNECTIONS_SERVICE_STATES, ConnectionsIdArgs,
    ConnectionsReorderArgs, SecretStorageStatus,
};
use kira_wire::channels::{CONNECTION_STATE, CONNECTIONS_CHANGED};
use kira_wire::model::{ConnectionState, ConnectionSummary};

/// Records and live state of each connection. Held in one entity for the app.
#[derive(Default)]
pub struct Connections {
    records: Vec<ConnectionSummary>,
    states: HashMap<String, ConnectionState>,
    secret_storage: Option<SecretStorageStatus>,
    followed: Vec<Subscription>,
    /// Pushed since the running `hydrate` asked: newer than what it will answer.
    listed_since: bool,
    stated_since: HashSet<String>,
}

impl Connections {
    /// The app's store, made on first use.
    pub fn shared(cx: &mut App) -> Entity<Self> {
        Shared::get_or_new(cx, |_| Self::default())
    }

    pub fn state(&self, connection_id: &str) -> Option<&ConnectionState> {
        self.states.get(connection_id)
    }

    /// The wire status name; `disconnected` for a connection with no state.
    pub fn status(&self, connection_id: &str) -> &str {
        self.state(connection_id)
            .map_or("disconnected", |state| &state.status)
    }

    /// A capability the live connection reports.
    pub fn has_cap(&self, connection_id: &str, cap: &str) -> bool {
        self.state(connection_id)
            .is_some_and(|state| state.caps[cap] == true)
    }

    pub fn apply(&mut self, state: ConnectionState) {
        self.states.insert(state.connection_id.clone(), state);
    }

    pub fn records(&self) -> &[ConnectionSummary] {
        &self.records
    }

    pub fn record(&self, id: &str) -> Option<&ConnectionSummary> {
        self.records.iter().find(|r| r.id == id)
    }

    pub fn secret_storage(&self) -> Option<&SecretStorageStatus> {
        self.secret_storage.as_ref()
    }

    /// Upsert, never push: the change event and the call's own answer race.
    pub fn upsert(&mut self, record: ConnectionSummary, cx: &mut Context<Self>) {
        match self.records.iter_mut().find(|r| r.id == record.id) {
            Some(held) => *held = record,
            None => self.records.push(record),
        }
        cx.notify();
    }

    /// Reads the list, the states and the secret storage once, then follows their events.
    pub fn hydrate(&mut self, cx: &mut Context<Self>) -> Task<Result<(), CallError>> {
        let records = client::call(CONNECTIONS_SERVICE_LIST, [], cx);
        let states = client::call(CONNECTIONS_SERVICE_STATES, [], cx);
        let storage = client::call(CONNECTIONS_SERVICE_SECRETS_STATUS, [], cx);
        self.follow(cx);
        self.listed_since = false;
        self.stated_since.clear();
        cx.spawn(async move |this, cx| {
            let records = records.wait().await?;
            let states = states.wait().await?;
            let storage = storage.wait().await?;
            this.update(cx, |this, cx| {
                if !this.listed_since {
                    this.records = records;
                }
                // The answer holds every live state, but for those told since it was asked.
                this.states.retain(|id, _| this.stated_since.contains(id));
                for state in states {
                    if !this.stated_since.contains(&state.connection_id) {
                        this.apply(state);
                    }
                }
                this.secret_storage = Some(storage);
                cx.notify();
            })
            .ok();
            Ok(())
        })
    }

    fn follow(&mut self, cx: &mut Context<Self>) {
        if !self.followed.is_empty() {
            return;
        }
        let store = cx.entity().downgrade();
        let states = store.clone();
        let restarted = store.clone();
        let read_again = store.clone();
        self.followed = vec![
            // A new data program holds no live connection and says nothing of the old ones.
            hub::on_data_dropped(cx, move |cx| {
                restarted
                    .update(cx, |this, cx| {
                        this.states.clear();
                        cx.notify();
                    })
                    .ok();
            }),
            hub::on_resync(cx, move |cx| {
                read_again
                    .update(cx, |this, cx| {
                        let read = this.hydrate(cx);
                        cx.spawn(async move |_, _| {
                            if let Err(error) = read.await {
                                let what = "cannot read connections";
                                kira_core::log::warn("connections", what, Some(&error));
                            }
                        })
                        .detach();
                    })
                    .ok();
            }),
            hub::subscribe(CONNECTION_STATE, cx, move |push, cx| {
                if let Ok(state) = push.payload {
                    states
                        .update(cx, |this, cx| {
                            this.stated_since.insert(state.connection_id.clone());
                            this.apply(state);
                            cx.notify();
                        })
                        .ok();
                }
            }),
            hub::subscribe(CONNECTIONS_CHANGED, cx, move |push, cx| {
                if let Ok(records) = push.payload {
                    let listed = records.iter().map(|r| r.id.as_str()).collect();
                    kira_core::tabs::store::drop_unlisted_connections(&listed, cx);
                    store
                        .update(cx, |this, cx| {
                            this.listed_since = true;
                            this.records = records;
                            cx.notify();
                        })
                        .ok();
                }
            }),
        ];
    }

    pub fn connect(&mut self, id: &str, cx: &mut Context<Self>) -> Task<Result<(), CallError>> {
        self.set_state_by(CONNECTIONS_SERVICE_CONNECT, id, cx)
    }

    pub fn disconnect(&mut self, id: &str, cx: &mut Context<Self>) -> Task<Result<(), CallError>> {
        self.set_state_by(CONNECTIONS_SERVICE_DISCONNECT, id, cx)
    }

    fn set_state_by(
        &mut self,
        method: kira_wire::Method<(ConnectionsIdArgs,), ConnectionState>,
        id: &str,
        cx: &mut Context<Self>,
    ) -> Task<Result<(), CallError>> {
        let call = client::call(method, (id_args(id),), cx);
        cx.spawn(async move |this, cx| {
            let state = call.wait().await?;
            this.update(cx, |this, cx| {
                this.apply(state);
                cx.notify();
            })
            .ok();
            Ok(())
        })
    }

    pub fn duplicate(
        &mut self,
        id: &str,
        cx: &mut Context<Self>,
    ) -> Task<Result<ConnectionSummary, CallError>> {
        let call = client::call(CONNECTIONS_SERVICE_DUPLICATE, (id_args(id),), cx);
        cx.spawn(async move |this, cx| {
            let created = call.wait().await?;
            this.update(cx, |this, cx| this.upsert(created.clone(), cx))
                .ok();
            Ok(created)
        })
    }

    /// Saves a new order of every connection.
    pub fn reorder(
        &mut self,
        ids: Vec<String>,
        cx: &mut Context<Self>,
    ) -> Task<Result<(), CallError>> {
        let call = client::call(
            CONNECTIONS_SERVICE_REORDER,
            (ConnectionsReorderArgs { ids },),
            cx,
        );
        cx.spawn(async move |this, cx| {
            let records = call.wait().await?;
            this.update(cx, |this, cx| {
                this.records = records;
                cx.notify();
            })
            .ok();
            Ok(())
        })
    }

    pub fn delete(&mut self, id: &str, cx: &mut Context<Self>) -> Task<Result<(), CallError>> {
        let call = client::call(CONNECTIONS_SERVICE_DELETE, (id_args(id),), cx);
        let id = id.to_owned();
        cx.spawn(async move |this, cx| {
            call.wait().await?;
            this.update(cx, |this, cx| {
                this.records.retain(|r| r.id != id);
                this.states.remove(&id);
                cx.notify();
            })
            .ok();
            Ok(())
        })
    }
}

/// What the throttle field takes, operations a second; zero is no throttle.
pub const THROTTLE_RANGE: (f64, f64) = (0.01, 1000.0);
/// What the expensive query threshold takes, in rows.
pub const EXPLAIN_THRESHOLD_RANGE: (f64, f64) = (1_000.0, 1_000_000_000.0);
/// The longest wait a preconnect command may ask for, in seconds.
pub const PRECONNECT_DELAY_MAX_S: f64 = 300.0;
/// From this MCP timeout on, in seconds, the throttle's wait can use it up.
pub const THROTTLED_TIMEOUT_S: f64 = 28.0;

/// A local file path in `database`: no host, port, username or password.
pub fn is_file_kind(kind: &str) -> bool {
    kind == "sqlite"
}

pub fn is_aws_kind(kind: &str) -> bool {
    matches!(kind, "sqs" | "s3")
}

fn id_args(id: &str) -> ConnectionsIdArgs {
    ConnectionsIdArgs { id: id.to_owned() }
}
