//! The MCP proxy.

use serde::{Deserialize, Serialize};

use super::{Type, id};
use crate::wire::is_zero;

// The MCP servers the daemon proxies to the desktop.
pub const MCP_AGENT: &str = "agent";
pub const MCP_DB: &str = "db";
pub const MCP_SCRIPT: &str = "script";

/// Asks where agents reach the daemon's MCP proxy.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct McpEnv {
    pub t: Type<{ id::MCP_ENV }>,
    #[serde(rename = "id")]
    pub req: u64,
}

/// The loopback ports of the proxy listeners, reused on restart. `script` is 0 from a daemon that
/// has no script listener.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct McpEnvReply {
    pub t: Type<{ id::MCP_ENV_REPLY }>,
    #[serde(rename = "id")]
    pub req: u64,
    pub agent: i64,
    pub db: i64,
    #[serde(skip_serializing_if = "is_zero")]
    pub script: i64,
}

/// Sent by the daemon on a new stream to the desktop link, one per connection an agent opens to a
/// listener. The desktop answers `McpReady` or `Error`, then the stream carries raw HTTP bytes.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct McpDial {
    pub t: Type<{ id::MCP_DIAL }>,
    pub which: String,
}

/// Accepts an `McpDial`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct McpReady {
    pub t: Type<{ id::MCP_READY }>,
}
