//! Whether a connection tab may load, or shows only its reconnect button.

use crate::connections::Connections;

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
