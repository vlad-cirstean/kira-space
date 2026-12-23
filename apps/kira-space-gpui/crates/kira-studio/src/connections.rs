//! Saved connections and their state.

use std::collections::HashMap;

use kira_wire::model::ConnectionState;

/// Live state of each connection, fed by the connect path. Held in one entity for the app.
#[derive(Debug, Default)]
pub struct Connections {
    states: HashMap<String, ConnectionState>,
}

impl Connections {
    pub fn state(&self, connection_id: &str) -> Option<&ConnectionState> {
        self.states.get(connection_id)
    }

    /// The wire status name; `disconnected` for a connection with no state.
    pub fn status(&self, connection_id: &str) -> &str {
        self.state(connection_id)
            .map_or("disconnected", |state| &state.status)
    }

    pub fn apply(&mut self, state: ConnectionState) {
        self.states.insert(state.connection_id.clone(), state);
    }
}
