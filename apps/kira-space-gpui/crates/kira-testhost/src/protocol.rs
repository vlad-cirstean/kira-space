//! The wire of `docs/architecture/gpui-testing.md`: requests and replies.

use std::collections::BTreeMap;

use kira_backend::message::WireError;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use serde_json::value::RawValue;

use crate::faults::Fault;

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Phase {
    Down,
    Up,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Answered {
    pub(crate) call: u64,
    #[serde(default)]
    pub(crate) result: Value,
    pub(crate) error: Option<WireError>,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "cmd", rename_all = "lowercase")]
pub(crate) enum Command {
    Open(Open),
    Close,
    /// Answers what local storage holds now.
    Storage {},
    /// Counts, by type, the entities made since the context opened and still alive.
    Retention {},
    /// How often the window has drawn since it opened.
    Draws {},
    Mouse {
        r#type: MouseKind,
        x: f32,
        y: f32,
        #[serde(default)]
        button: Button,
        clicks: Option<usize>,
        #[serde(default)]
        modifiers: Vec<String>,
        /// The focus stays where it is, as under a DOM `element.click()`.
        #[serde(default)]
        hold_focus: bool,
    },
    Wheel {
        x: f32,
        y: f32,
        dx: f32,
        dy: f32,
        #[serde(default)]
        modifiers: Vec<String>,
        /// `started` opens a new gesture; absent, the event moves the one under way.
        #[serde(default)]
        phase: Option<String>,
    },
    Hit {
        node: usize,
        x: f32,
        y: f32,
    },
    Focus {
        node: usize,
    },
    /// Writes a picture of the window; only for a context opened with `pixels`.
    Screenshot {
        path: String,
    },
    /// Takes the keyboard focus away from whatever holds it.
    Blur {},
    /// Whether the app's window is the active one, as when the user leaves for another app.
    Activate {
        active: bool,
    },
    /// The text selected in the window, as copy would take it.
    Selection {},
    /// The pointer the window asks for where the mouse is, by its CSS name.
    Cursor {},
    /// From now on background work started through `kira_core::background` stays unstarted.
    HoldWork {},
    /// Switches the app to the pseudo-locale.
    PseudoLocale {},
    Key {
        key: String,
        /// One half of a press; both halves when absent.
        phase: Option<Phase>,
    },
    Text {
        text: String,
        /// One commit of the whole string, as an input method inserts it, not a key per character.
        #[serde(default)]
        whole: bool,
    },
    Resize {
        width: f32,
        height: f32,
    },
    Answer {
        call: u64,
        #[serde(default)]
        result: Value,
        error: Option<WireError>,
        #[serde(rename = "delayMs")]
        delay_ms: Option<u64>,
    },
    /// Answers that were ready together: each settles as one sent alone, and one reply reports
    /// them all.
    Answers {
        answers: Vec<Answered>,
    },
    Emit {
        channel: String,
        #[serde(default)]
        payload: Value,
        window: Option<String>,
        #[serde(default)]
        focused: bool,
    },
    Stream {
        stream: u64,
        data: Option<String>,
        #[serde(default)]
        close: bool,
    },
    Clock {
        advance: Option<u64>,
        #[serde(default)]
        next: bool,
    },
    Clipboard {
        text: Option<String>,
    },
    // The rest is for `--window` only.
    /// Reads the tree and the window list, and nothing else.
    Read {},
    /// What a click on the app's Dock icon does: there is none to click on this display.
    Reopen {},
    /// Asks a window to close, as its title bar's button does.
    #[serde(rename = "closewindow")]
    CloseWindow {},
    /// A backend call of the driver's own.
    Call {
        method: String,
        #[serde(default)]
        args: Value,
    },
    /// The app's memory and the longest the UI thread stalled since the last `stats`.
    Stats {},
}

#[derive(Debug, Deserialize)]
pub(crate) struct Open {
    pub(crate) view: String,
    pub(crate) width: f32,
    pub(crate) height: f32,
    #[serde(default)]
    pub(crate) storage: BTreeMap<String, String>,
    /// Wall time at the start, in ms since the epoch.
    pub(crate) now: Option<i64>,
    /// An IANA zone name; UTC when absent.
    pub(crate) timezone: Option<String>,
    /// A BCP 47 tag; `en-US` when absent.
    pub(crate) locale: Option<String>,
    /// The app takes itself to run on macOS, so it shows and binds the Mac's shortcuts.
    #[serde(default)]
    pub(crate) mac: bool,
    #[serde(rename = "windowKey")]
    pub(crate) window_key: Option<String>,
    /// Gives the window a renderer, so that `screenshot` can draw it.
    #[serde(default)]
    pub(crate) pixels: bool,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum MouseKind {
    Move,
    Down,
    Up,
}

#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Button {
    #[default]
    Left,
    Right,
    Middle,
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum ErrorKind {
    NotBuilt,
    Panic,
    Closed,
    BadRequest,
    Animating,
}

#[derive(Debug, Serialize)]
pub(crate) struct Error {
    pub(crate) kind: ErrorKind,
    pub(crate) message: String,
}

impl Error {
    pub(crate) fn new(kind: ErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }

    pub(crate) fn bad(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::BadRequest, message)
    }
}

#[derive(Debug, Serialize)]
pub(crate) struct Call {
    pub(crate) id: u64,
    pub(crate) method: String,
    pub(crate) args: Value,
}

#[derive(Debug, Serialize)]
#[serde(untagged)]
pub(crate) enum StreamEvent {
    Opened { stream: u64, opened: &'static str },
    Data { stream: u64, data: String },
    Closed { stream: u64, closed: bool },
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Reply {
    pub(crate) id: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) error: Option<Error>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) calls: Vec<Call>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) cancelled: Vec<u64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) streams: Vec<StreamEvent>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) tree: Option<Box<RawValue>>,
    /// The open windows, in `--window` mode.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) windows: Option<Value>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) errors: Vec<Fault>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) raw_text: Vec<String>,
    /// How long the app took over this request: its dispatch, tasks and the draws they caused.
    /// The timed specs read it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) busy_ms: Option<f64>,
}
