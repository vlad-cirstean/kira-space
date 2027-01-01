//! The hook relay and daemon housekeeping. Hook records themselves travel as `Record` frames.

use serde::{Deserialize, Serialize};

use super::{Type, id};
use crate::wire::nil_bytes;

// Error codes the daemon answers control requests with. `unavailable`: the peer a request needs is
// not there.
pub const CODE_NO_SESSION: &str = "noSession";
pub const CODE_CONFLICT: &str = "conflict";
pub const CODE_BAD_REQUEST: &str = "badRequest";
pub const CODE_EXITED: &str = "exited";
pub const CODE_INTERNAL: &str = "internal";
pub const CODE_UNAVAILABLE: &str = "unavailable";

/// The desktop's answer to a decision hook: `body` is the HTTP response body the hook shim hands
/// back to the agent. `seq` is the hook record's seq in the session's journal.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct HookReply {
    pub t: Type<{ id::HOOK_REPLY }>,
    pub session: String,
    pub seq: u64,
    #[serde(with = "nil_bytes")]
    pub body: Vec<u8>,
}

/// Asks where agents reach the daemon's hook endpoint, for the agent of `terminal`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct HookEnv {
    pub t: Type<{ id::HOOK_ENV }>,
    #[serde(rename = "id")]
    pub req: u64,
    pub terminal: String,
}

/// What the agent environment needs. The token authenticates hooks of the asked terminal only.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct HookEnvReply {
    pub t: Type<{ id::HOOK_ENV_REPLY }>,
    #[serde(rename = "id")]
    pub req: u64,
    pub socket: String,
    pub token: String,
}

// By hand, so that printing the reply or a `Message` holding it never shows the token.
impl std::fmt::Debug for HookEnvReply {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HookEnvReply")
            .field("req", &self.req)
            .field("socket", &self.socket)
            .finish_non_exhaustive()
    }
}

/// Deletes an exited session and its journal. A running session answers `Error{conflict}`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Forget {
    pub t: Type<{ id::FORGET }>,
    #[serde(rename = "id")]
    pub req: u64,
    pub session: String,
}

/// Answers `Forget`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Forgotten {
    pub t: Type<{ id::FORGOTTEN }>,
    #[serde(rename = "id")]
    pub req: u64,
}

/// Asks a daemon started with `KIRA_RUNNER_DEBUG=1` for its resource counts; any other answers
/// `Error{unsupported}`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Debug {
    pub t: Type<{ id::DEBUG }>,
    #[serde(rename = "id")]
    pub req: u64,
}

/// Answers `Debug`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DebugInfo {
    pub t: Type<{ id::DEBUG_INFO }>,
    #[serde(rename = "id")]
    pub req: u64,
    pub goroutines: i64,
    pub fds: i64,
    pub sessions: i64,
    pub live: i64,
}
