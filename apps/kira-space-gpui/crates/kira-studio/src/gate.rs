//! Whether a connection tab may load, or shows only its reconnect button.

use gpui::{App, AppContext as _, Entity, Global, Task};
use kira_backend::CallError;
use kira_query::client;
use kira_wire::bridge::{CONNECTIONS_SERVICE_CONNECT, ConnectionsIdArgs};

use crate::connections::Connections;

struct Shared(Entity<Connections>);

impl Global for Shared {}

/// The app's one connection-state entity, created on first use.
pub fn connections(cx: &mut App) -> Entity<Connections> {
    if let Some(shared) = cx.try_global::<Shared>() {
        return shared.0.clone();
    }
    let entity = cx.new(|_| Connections::default());
    cx.set_global(Shared(entity.clone()));
    entity
}

/// Connects a saved connection and records the state it answers.
pub fn reconnect(connection_id: &str, cx: &mut App) -> Task<Result<(), CallError>> {
    let args = ConnectionsIdArgs {
        id: connection_id.to_owned(),
    };
    let call = client::call(CONNECTIONS_SERVICE_CONNECT, (args,), cx);
    let states = connections(cx);
    cx.spawn(async move |cx| {
        let state = call.wait().await?;
        states.update(cx, |states, cx| {
            states.apply(state);
            cx.notify();
        });
        Ok(())
    })
}

/// One tab's gate. A restored tab loads nothing until the user asks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConnectionGate {
    pub connection_id: Option<String>,
    /// False for a tab restored from disk and not yet pressed.
    pub hydrated: bool,
}

impl ConnectionGate {
    pub fn needs_reconnect(&self, connections: &Connections) -> bool {
        let connected = self
            .connection_id
            .as_deref()
            .is_some_and(|id| connections.status(id) == "connected");
        !self.hydrated || !connected
    }
}

/// Whether the live connection reports `capability`.
pub fn can(connection_id: &str, capability: &str, cx: &mut App) -> bool {
    connections(cx)
        .read(cx)
        .state(connection_id)
        .is_some_and(|state| state.caps[capability] == true)
}
