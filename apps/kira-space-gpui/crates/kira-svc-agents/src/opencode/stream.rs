//! Reads `opencode run --format json`: one JSON event per line (partly verified: every line has
//! `type`, `timestamp` and a top-level `sessionID`).

use serde::Deserialize;
use serde_json::Value;

use crate::headless::{Line, STREAM_EVENT, STREAM_STDERR, STREAM_STDOUT};
use crate::opencode::facts::RESUME_LOST_MARKERS;

/// One line, reduced to what Kira uses.
#[derive(Default)]
pub(super) struct ParsedEvent {
    /// The conversation id the line carried.
    pub session_id: Option<String>,
    pub lines: Vec<Line>,
    /// The message of an error event.
    pub error: Option<String>,
    pub cost: Option<f64>,
    pub text: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Message {
    #[serde(rename = "type")]
    kind: Option<String>,
    #[serde(rename = "sessionID")]
    session_id: Option<String>,
    text: Option<String>,
    cost: Option<f64>,
    error: Option<Value>,
    part: Option<Part>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Part {
    #[serde(rename = "sessionID")]
    session_id: Option<String>,
    text: Option<String>,
    tool: Option<String>,
    cost: Option<f64>,
}

fn line(stream: &'static str, text: impl Into<String>) -> Line {
    Line {
        stream,
        text: text.into(),
    }
}

fn filled(text: Option<String>) -> Option<String> {
    text.filter(|text| !text.is_empty())
}

/// `None` for a line that is no event.
pub(super) fn parse_event(raw: &str) -> Option<ParsedEvent> {
    let message: Message = serde_json::from_str(raw.trim()).ok()?;
    let kind = filled(message.kind)?;
    let part = message.part.unwrap_or_default();
    let mut event = ParsedEvent {
        session_id: filled(message.session_id).or_else(|| filled(part.session_id)),
        cost: message.cost.or(part.cost),
        ..ParsedEvent::default()
    };
    if kind == "error" || message.error.is_some() {
        let text = error_message(message.error.as_ref());
        event.lines = vec![line(STREAM_STDERR, text.clone())];
        event.error = Some(text);
        return Some(event);
    }
    let text = filled(part.text).or_else(|| filled(message.text));
    match (kind.as_str(), text, filled(part.tool)) {
        ("text", Some(text), _) => {
            event.lines = text
                .trim_end_matches('\n')
                .split('\n')
                .map(|row| line(STREAM_STDOUT, row))
                .collect();
            event.text = Some(text);
        }
        (kind, _, Some(tool)) if kind.contains("tool") => {
            event.lines = vec![line(STREAM_EVENT, format!("tool: {tool}"))];
        }
        _ => {}
    }
    Some(event)
}

/// `error.data.message`, else `error.message`, else `error.name`, else the plain string.
fn error_message(error: Option<&Value>) -> String {
    let text = |at: &str| {
        error
            .and_then(|error| error.pointer(at))
            .and_then(Value::as_str)
            .filter(|text| !text.is_empty())
    };
    text("/data/message")
        .or_else(|| text("/message"))
        .or_else(|| text("/name"))
        .or_else(|| text(""))
        .unwrap_or("agent reported an error")
        .to_owned()
}

/// Whether a stderr line says the resumed conversation does not exist (unverified).
pub(super) fn resume_lost(line: &str) -> bool {
    let line = line.to_lowercase();
    RESUME_LOST_MARKERS
        .iter()
        .any(|marker| line.contains(marker))
}
