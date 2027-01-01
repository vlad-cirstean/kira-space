//! Sessions: spawn, attach, input and the record stream.

use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

use super::{Type, id};
use crate::codec;
use crate::frame::ProtoError;
use crate::payload::ExitPayload;
use crate::wire::{is_zero, nil_list, shown};

// Session modes: an interactive agent on a pseudo-terminal, or a headless one on pipes.
pub const MODE_PTY: &str = "pty";
pub const MODE_PIPE: &str = "pipe";

// Why a `Detached` was sent: a newer `Attach` won, every record up to the exit was sent, or
// `from_seq` is past the journal.
pub const DETACH_SUPERSEDED: &str = "superseded";
pub const DETACH_EXITED: &str = "exited";
pub const DETACH_AHEAD: &str = "ahead";

// Stream ids of a `LinePayload`.
pub const STREAM_STDOUT: u8 = 1;
pub const STREAM_STDERR: u8 = 2;

// Ops of a `MetaPayload`.
pub const META_SPAWN: &str = "spawn";
pub const META_RESIZE: &str = "resize";

// Session tag kinds. An empty kind is shown as other.
pub const TAG_AGENT: &str = "agent";
pub const TAG_RUN: &str = "run";
pub const TAG_SCRIPT: &str = "script";

/// What a session is for, so a listing can tell work apart without the desktop.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tag {
    pub kind: String,
    /// The desktop's id for the work.
    #[serde(skip_serializing_if = "is_zero")]
    pub owner: String,
    #[serde(skip_serializing_if = "is_zero")]
    pub title: String,
}

// The title can be prompt text.
shown!(Tag { kind, owner });

/// `SpawnSpec` and the `Spawn` that carries it, from one field list: Go embeds the one in the
/// other, and `flatten` would write a map of indefinite length, which the peer refuses.
macro_rules! spawn_messages {
    ($($(#[$attr:meta])* $field:ident: $ty:ty,)*) => {
        /// One agent child. An empty `env` means the daemon's user environment. Spawning an
        /// existing session id with the same spec is a no-op, so a retried `Spawn` never starts a
        /// second child.
        #[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(default, rename_all = "camelCase")]
        pub struct SpawnSpec {
            $($(#[$attr])* pub $field: $ty,)*
        }

        /// Starts a session. `req` pairs the `Spawned` or `Error` answer.
        #[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(default, rename_all = "camelCase")]
        pub struct Spawn {
            pub t: Type<{ id::SPAWN }>,
            #[serde(rename = "id")]
            pub req: u64,
            $($(#[$attr])* pub $field: $ty,)*
        }

        shown!(SpawnSpec { session, mode, dir, cols, rows, close_stdin, tag }
            names { env, add_env } len { argv, stdin });
        shown!(Spawn { req, session, mode, dir, cols, rows, close_stdin, tag }
            names { env, add_env } len { argv, stdin });

        impl Spawn {
            pub fn new(req: u64, spec: SpawnSpec) -> Self {
                let SpawnSpec { $($field,)* } = spec;
                Self { t: Type, req, $($field,)* }
            }

            pub fn spec(&self) -> SpawnSpec {
                let Self { t: _, req: _, $($field,)* } = self.clone();
                SpawnSpec { $($field,)* }
            }
        }
    };
}

spawn_messages! {
    session: String,
    mode: String,
    #[serde(with = "nil_list")]
    argv: Vec<String>,
    #[serde(skip_serializing_if = "is_zero")]
    env: Vec<String>,
    /// Appended to the environment the child gets: the daemon's own base or `env`.
    #[serde(skip_serializing_if = "is_zero")]
    add_env: Vec<String>,
    #[serde(skip_serializing_if = "is_zero")]
    dir: String,
    #[serde(skip_serializing_if = "is_zero")]
    cols: u16,
    #[serde(skip_serializing_if = "is_zero")]
    rows: u16,
    /// Pipe: written at start.
    #[serde(with = "serde_bytes", skip_serializing_if = "is_zero")]
    stdin: Vec<u8>,
    #[serde(skip_serializing_if = "is_zero")]
    close_stdin: bool,
    #[serde(skip_serializing_if = "is_zero")]
    tag: Tag,
}

impl SpawnSpec {
    /// Identifies the spec without exposing its environment.
    pub fn digest(&self) -> Result<String, ProtoError> {
        let sum = Sha256::digest(codec::encode(self)?);
        Ok(kira_base::digest::hex(&sum[..8]))
    }
}

/// Answers `Spawn`. `created` is false when the session already existed.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Spawned {
    pub t: Type<{ id::SPAWNED }>,
    #[serde(rename = "id")]
    pub req: u64,
    pub session: String,
    pub created: bool,
    pub last_seq: u64,
    /// The child's pid on the runner's host, 0 once it exited.
    #[serde(skip_serializing_if = "is_zero")]
    pub pid: i64,
}

/// Opens a record stream from `from_seq`. A second `Attach` supersedes the first. `owner` names the
/// client instance and `link_gen` counts its links: an `Attach` from a link older than the holding
/// one is stale and never supersedes. Both are zero from a client that sends none.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Attach {
    pub t: Type<{ id::ATTACH }>,
    pub session: String,
    pub from_seq: u64,
    #[serde(skip_serializing_if = "is_zero")]
    pub owner: String,
    #[serde(rename = "gen", skip_serializing_if = "is_zero")]
    pub link_gen: u64,
}

/// Ends an `Attach` stream from the client side.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Detach {
    pub t: Type<{ id::DETACH }>,
    pub session: String,
}

/// The highest seq the client applied and persisted.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ack {
    pub t: Type<{ id::ACK }>,
    pub session: String,
    pub seq: u64,
}

/// Writes to the child's terminal or stdin. `eof` closes a pipe session's stdin.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Input {
    pub t: Type<{ id::INPUT }>,
    pub session: String,
    #[serde(with = "serde_bytes", skip_serializing_if = "is_zero")]
    pub data: Vec<u8>,
    #[serde(skip_serializing_if = "is_zero")]
    pub eof: bool,
}

shown!(Input { session, eof } len { data });

/// Sets a PTY session's window size.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Resize {
    pub t: Type<{ id::RESIZE }>,
    pub session: String,
    pub cols: u16,
    pub rows: u16,
}

/// Sends `sig` to the session's process group.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Signal {
    pub t: Type<{ id::SIGNAL }>,
    pub session: String,
    pub sig: i64,
}

/// Asks for every session the runner holds.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct List {
    pub t: Type<{ id::LIST }>,
    #[serde(rename = "id")]
    pub req: u64,
}

/// One session in a `SessionList`. `exit` is set once the child ended. `tag`, `pid` and
/// `start_ms` come from daemons that know them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SessionInfo {
    pub session: String,
    pub mode: String,
    pub running: bool,
    pub last_seq: u64,
    pub acked: u64,
    /// Journal disk full, child blocked.
    #[serde(skip_serializing_if = "is_zero")]
    pub paused: bool,
    #[serde(skip_serializing_if = "is_zero")]
    pub exit: Option<ExitPayload>,
    #[serde(skip_serializing_if = "is_zero")]
    pub tag: Tag,
    /// The child's pid on the runner's host, only while running.
    #[serde(skip_serializing_if = "is_zero")]
    pub pid: i64,
    #[serde(skip_serializing_if = "is_zero")]
    pub start_ms: i64,
}

/// Answers `List`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SessionList {
    pub t: Type<{ id::SESSION_LIST }>,
    #[serde(rename = "id")]
    pub req: u64,
    #[serde(with = "nil_list")]
    pub sessions: Vec<SessionInfo>,
}

/// One journal record on an `Attach` stream. `kind` is the journal's; `payload` is raw PTY bytes
/// for output and an encoded payload for the others.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Record {
    pub t: Type<{ id::RECORD }>,
    pub session: String,
    pub kind: u8,
    pub seq: u64,
    #[serde(with = "serde_bytes", skip_serializing_if = "is_zero")]
    pub payload: Vec<u8>,
}

shown!(Record { session, kind, seq } len { payload });

/// The last frame on an `Attach` stream.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Detached {
    pub t: Type<{ id::DETACHED }>,
    pub session: String,
    pub reason: String,
}
