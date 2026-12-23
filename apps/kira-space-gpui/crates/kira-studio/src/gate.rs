//! Whether a connection tab may load, or shows only its reconnect button.

use gpui::{App, AppContext as _, Entity, Global};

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
