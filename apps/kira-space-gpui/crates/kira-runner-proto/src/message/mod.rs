//! Every message of the link. `t` comes first and carries the type id. Ids: 1 to 15 handshake and
//! errors, 16 to 34 sessions, 35 to 47 file ops, 64 to 95 git, 96 to 99 MCP, 100 and 101 stop.

mod file;
mod git;
mod hook;
mod mcp;
mod session;
mod stop;

use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer, de};

pub use file::*;
pub use git::*;
pub use hook::*;
pub use mcp::*;
pub use session::*;
pub use stop::*;

use crate::codec;
use crate::frame::ProtoError;
use crate::wire::is_zero;

/// The `t` of a message of type `N`: writes `N` and refuses any other number.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Type<const N: u64>;

impl<const N: u64> Serialize for Type<N> {
    fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        to.serialize_u64(N)
    }
}

impl<'de, const N: u64> Deserialize<'de> for Type<N> {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        let id = u64::deserialize(from)?;
        if id == N {
            Ok(Self)
        } else {
            Err(de::Error::custom(format_args!("type {id} is not {N}")))
        }
    }
}

macro_rules! messages {
    ($($id:ident => $name:ident,)*) => {
        #[derive(Clone, Debug, PartialEq, Eq)]
        pub enum Message {
            $($name($name),)*
        }

        // The table and each struct's `t` agree.
        $(const _: fn(&$name) -> &Type<{ id::$id }> = |message| &message.t;)*

        impl Message {
            /// Every registered type id with its name.
            pub const TYPES: &[(u64, &str)] = &[$((id::$id, stringify!($name)),)*];

            pub fn type_id(&self) -> u64 {
                match self {
                    $(Self::$name(_) => id::$id,)*
                }
            }

            pub(crate) fn encode(&self) -> Result<Vec<u8>, ProtoError> {
                match self {
                    $(Self::$name(message) => codec::encode(message),)*
                }
            }

            fn decode_as(type_id: u64, body: &[u8]) -> Result<Self, ProtoError> {
                match type_id {
                    $(id::$id => codec::typed(body).map(Self::$name),)*
                    unknown => Err(ProtoError::UnknownType(unknown)),
                }
            }
        }

        $(impl From<$name> for Message {
            fn from(message: $name) -> Self {
                Self::$name(message)
            }
        })*
    };
}

pub mod id {
    pub const HELLO: u64 = 1;
    pub const HELLO_ACK: u64 = 2;
    pub const HELLO_REJECT: u64 = 3;
    pub const ERROR: u64 = 4;
    pub const SPAWN: u64 = 16;
    pub const SPAWNED: u64 = 17;
    pub const ATTACH: u64 = 18;
    pub const DETACH: u64 = 19;
    pub const ACK: u64 = 20;
    pub const INPUT: u64 = 21;
    pub const RESIZE: u64 = 22;
    pub const SIGNAL: u64 = 23;
    pub const LIST: u64 = 24;
    pub const SESSION_LIST: u64 = 25;
    pub const RECORD: u64 = 26;
    pub const DETACHED: u64 = 27;
    pub const HOOK_REPLY: u64 = 28;
    pub const HOOK_ENV: u64 = 29;
    pub const HOOK_ENV_REPLY: u64 = 30;
    pub const FORGET: u64 = 31;
    pub const FORGOTTEN: u64 = 32;
    pub const DEBUG: u64 = 33;
    pub const DEBUG_INFO: u64 = 34;
    pub const FILE_STAT: u64 = 35;
    pub const FILE_STATUS: u64 = 36;
    pub const FILE_READ: u64 = 37;
    pub const FILE_DATA: u64 = 38;
    pub const FILE_LIST: u64 = 39;
    pub const FILE_ENTRIES: u64 = 40;
    pub const FILE_WRITE: u64 = 41;
    pub const FILE_REMOVE: u64 = 42;
    pub const FILE_RENAME: u64 = 43;
    pub const FILE_DONE: u64 = 44;
    pub const FILE_WATCH: u64 = 45;
    pub const FILE_WATCHING: u64 = 46;
    pub const FILE_CHANGE: u64 = 47;
    pub const GIT_EXEC: u64 = 64;
    pub const GIT_RESULT: u64 = 65;
    pub const PACK_STREAM: u64 = 66;
    pub const PACK_READY: u64 = 67;
    pub const BRIDGE_OPEN: u64 = 68;
    pub const SERVE: u64 = 69;
    pub const SERVED: u64 = 70;
    pub const ROUTED_OP: u64 = 71;
    pub const OP_STEP: u64 = 72;
    pub const OP_DONE: u64 = 73;
    pub const OP_STATUS: u64 = 74;
    pub const OP_LIST: u64 = 75;
    pub const MCP_ENV: u64 = 96;
    pub const MCP_ENV_REPLY: u64 = 97;
    pub const MCP_DIAL: u64 = 98;
    pub const MCP_READY: u64 = 99;
    pub const STOP_ALL: u64 = 100;
    pub const STOPPED_ALL: u64 = 101;
}

messages! {
    HELLO => Hello,
    HELLO_ACK => HelloAck,
    HELLO_REJECT => HelloReject,
    ERROR => Error,
    SPAWN => Spawn,
    SPAWNED => Spawned,
    ATTACH => Attach,
    DETACH => Detach,
    ACK => Ack,
    INPUT => Input,
    RESIZE => Resize,
    SIGNAL => Signal,
    LIST => List,
    SESSION_LIST => SessionList,
    RECORD => Record,
    DETACHED => Detached,
    HOOK_REPLY => HookReply,
    HOOK_ENV => HookEnv,
    HOOK_ENV_REPLY => HookEnvReply,
    FORGET => Forget,
    FORGOTTEN => Forgotten,
    DEBUG => Debug,
    DEBUG_INFO => DebugInfo,
    FILE_STAT => FileStat,
    FILE_STATUS => FileStatus,
    FILE_READ => FileRead,
    FILE_DATA => FileData,
    FILE_LIST => FileList,
    FILE_ENTRIES => FileEntries,
    FILE_WRITE => FileWrite,
    FILE_REMOVE => FileRemove,
    FILE_RENAME => FileRename,
    FILE_DONE => FileDone,
    FILE_WATCH => FileWatch,
    FILE_WATCHING => FileWatching,
    FILE_CHANGE => FileChange,
    GIT_EXEC => GitExec,
    GIT_RESULT => GitResult,
    PACK_STREAM => PackStream,
    PACK_READY => PackReady,
    BRIDGE_OPEN => BridgeOpen,
    SERVE => Serve,
    SERVED => Served,
    ROUTED_OP => RoutedOp,
    OP_STEP => OpStep,
    OP_DONE => OpDone,
    OP_STATUS => OpStatus,
    OP_LIST => OpList,
    MCP_ENV => McpEnv,
    MCP_ENV_REPLY => McpEnvReply,
    MCP_DIAL => McpDial,
    MCP_READY => McpReady,
    STOP_ALL => StopAll,
    STOPPED_ALL => StoppedAll,
}

impl Message {
    /// Decodes one payload. Unknown keys are ignored.
    pub(crate) fn decode(body: &[u8]) -> Result<Self, ProtoError> {
        #[derive(Deserialize)]
        struct Head {
            #[serde(default)]
            t: u64,
        }

        codec::check(body)?;
        let Head { t } = codec::typed(body)?;
        if t == 0 {
            return Err(ProtoError::Malformed("missing type".into()));
        }
        Self::decode_as(t, body)
    }
}

/// The host a runner serves.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct HostInfo {
    pub os: String,
    pub arch: String,
    pub uid: i64,
    pub home: String,
}

/// Opens the handshake: the client speaks every proto in `min_proto..=proto`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Hello {
    pub t: Type<{ id::HELLO }>,
    pub proto: u64,
    pub min_proto: u64,
    pub kira_version: String,
}

/// Accepts a `Hello`. `proto` is the one proto the runner speaks.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct HelloAck {
    pub t: Type<{ id::HELLO_ACK }>,
    pub proto: u64,
    pub runner_version: String,
    pub host: HostInfo,
}

/// Refuses a `Hello`. `supported` is the lowest and highest proto the runner speaks.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct HelloReject {
    pub t: Type<{ id::HELLO_REJECT }>,
    pub reason: String,
    pub supported: [u64; 2],
}

/// Error codes the protocol itself and the daemon answer with; file ops add their own.
pub const CODE_UNSUPPORTED: &str = "unsupported";

/// Answers a request that failed. `req` is the request's id, 0 when none applies.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Error {
    pub t: Type<{ id::ERROR }>,
    pub code: String,
    pub message: String,
    #[serde(rename = "id", skip_serializing_if = "is_zero")]
    pub req: u64,
}

impl Error {
    pub fn unsupported(message: impl fmt::Display) -> Self {
        Self {
            code: CODE_UNSUPPORTED.into(),
            message: message.to_string(),
            ..Self::default()
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "runner error {}: {}", self.code, self.message)
    }
}

impl std::error::Error for Error {}
