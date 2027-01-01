//! Stopping every session.

use serde::{Deserialize, Serialize};

use super::{Type, id};
use crate::wire::{is_zero, nil_list};

// Grace bounds of `StopAll`.
pub const DEFAULT_STOP_GRACE_MS: u32 = 3000;
pub const MAX_STOP_GRACE_MS: u32 = 30_000;

/// Hangs up every running session, kills those still running after `grace_ms` (0 means
/// [`DEFAULT_STOP_GRACE_MS`]) and answers `StoppedAll`; `exit` then closes the daemon. It owns its
/// stream.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct StopAll {
    pub t: Type<{ id::STOP_ALL }>,
    #[serde(rename = "id")]
    pub req: u64,
    #[serde(skip_serializing_if = "is_zero")]
    pub grace_ms: u32,
    #[serde(skip_serializing_if = "is_zero")]
    pub exit: bool,
}

/// Answers `StopAll` with the sessions that were running when it started.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct StoppedAll {
    pub t: Type<{ id::STOPPED_ALL }>,
    #[serde(rename = "id")]
    pub req: u64,
    #[serde(with = "nil_list")]
    pub sessions: Vec<String>,
}
