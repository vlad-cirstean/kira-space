//! JSON payloads of the control, host and event lanes. A stream or call is named by its frame id.

use kira_wire::Json;
use kira_wire::hostcall::{OsEvent, WindowState};
use serde::{Deserialize, Serialize};

/// A control message. The host lane uses `call`, `cancel`, `result` and `error` of the same shape,
/// there with one object as `args`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "lowercase")]
pub enum Control {
    Hello {
        protocol: u32,
        schema: String,
        app: String,
    },
    Call {
        method: String,
        args: Json,
    },
    Cancel,
    Result {
        #[serde(default)]
        value: Json,
    },
    Error {
        error: WireError,
    },
    Open {
        stream: StreamName,
    },
    Close {
        stream: StreamName,
    },
    Window(WindowState),
    Os(OsEvent),
    Quit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StreamName {
    Engine,
    GitGraph,
}

/// What a result message has before its value's JSON text; `}` follows it. Both ends put it
/// around the text, so a large result is encoded once.
pub(crate) const RESULT_PREFIX: &[u8] = br#"{"t":"result","value":"#;

/// Go's `ipcerr.Error`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct WireError {
    pub code: String,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub details: Option<Json>,
}

/// One push event. `window` limits it to that window, `focused` to the focused one; with neither
/// it goes to all. Read `payload` with `kira_wire::decode`: Go writes a nil slice or map as `null`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Event {
    pub channel: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub focused: bool,
    #[serde(default)]
    pub payload: Json,
}

/// How events reach the app.
pub type Events = async_channel::Receiver<Event>;
