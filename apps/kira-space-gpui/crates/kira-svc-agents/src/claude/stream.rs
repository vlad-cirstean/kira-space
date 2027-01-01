//! Reads `claude -p --output-format stream-json`: one JSON message per line.

use serde::Deserialize;
use serde_json::Value;

use crate::headless::{
    Line, ResultEnd, RunResult, STREAM_EVENT, STREAM_STDERR, STREAM_STDOUT, cap_result,
};

const MAX_INPUT_CHARS: usize = 200;
const NO_CONVERSATION: &str = "No conversation found with session ID:";

#[derive(Default, Deserialize)]
#[serde(default)]
struct Message {
    #[serde(rename = "type")]
    kind: Option<String>,
    subtype: Option<String>,
    message: Body,
    session_id: Option<String>,
    num_turns: Option<i64>,
    tool_name: Option<String>,
    tool: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Body {
    content: Value,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Block {
    #[serde(rename = "type")]
    kind: Option<String>,
    text: Option<String>,
    name: Option<String>,
    input: Value,
    is_error: Option<bool>,
    content: Value,
}

fn line(stream: &'static str, text: impl Into<String>) -> Line {
    Line {
        stream,
        text: text.into(),
    }
}

/// The log lines of one message. Text that is no message is shown as it is; an unknown event gives
/// nothing.
pub(super) fn parse_line(raw: &str) -> Vec<Line> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Vec::new();
    }
    let message = serde_json::from_str::<Message>(raw).ok();
    let Some((kind, message)) = message.and_then(|m| Some((m.kind.clone()?, m))) else {
        return vec![line(STREAM_STDOUT, raw)];
    };
    match kind.as_str() {
        "" => vec![line(STREAM_STDOUT, raw)],
        "system" => system(&message),
        "assistant" | "user" => blocks(&message.message.content)
            .iter()
            .flat_map(block_lines)
            .collect(),
        "result" => vec![line(
            STREAM_EVENT,
            format!(
                "result: {} · {} turns",
                message.subtype.unwrap_or_default(),
                message.num_turns.unwrap_or_default()
            ),
        )],
        _ => Vec::new(),
    }
}

/// A plain-string content carries nothing to show.
fn blocks(content: &Value) -> Vec<Block> {
    Vec::<Block>::deserialize(content).unwrap_or_default()
}

fn system(message: &Message) -> Vec<Line> {
    match message.subtype.as_deref() {
        Some("init") => vec![line(
            STREAM_EVENT,
            format!(
                "session {}",
                message.session_id.as_deref().unwrap_or_default()
            ),
        )],
        Some("permission_denied") => {
            let name = message
                .tool_name
                .as_deref()
                .filter(|name| !name.is_empty())
                .or(message.tool.as_deref())
                .unwrap_or_default();
            vec![line(STREAM_STDERR, format!("denied: {name}"))]
        }
        _ => Vec::new(),
    }
}

fn block_lines(block: &Block) -> Vec<Line> {
    match block.kind.as_deref() {
        Some("text") => block
            .text
            .as_deref()
            .unwrap_or_default()
            .trim_end_matches('\n')
            .split('\n')
            .map(|text| line(STREAM_STDOUT, text))
            .collect(),
        Some("tool_use") => {
            let name = block.name.as_deref().unwrap_or_default();
            let argument = short_input(name, &block.input);
            vec![line(STREAM_STDOUT, format!("▸ {name}{argument}"))]
        }
        Some("tool_result") if block.is_error == Some(true) => {
            let text = result_text(&block.content);
            let first = text.trim().split('\n').next().unwrap_or_default();
            vec![line(STREAM_STDERR, format!("✕ {first}"))]
        }
        _ => Vec::new(),
    }
}

/// A tool result's content: a string, or an array of text blocks.
fn result_text(content: &Value) -> String {
    if let Some(text) = content.as_str() {
        return text.to_owned();
    }
    blocks(content)
        .into_iter()
        .filter(|block| block.kind.as_deref() == Some("text"))
        .map(|block| block.text.unwrap_or_default())
        .collect::<Vec<_>>()
        .join("\n")
}

/// The one-glance argument of a tool call: a Bash command's first line, or a file path.
fn short_input(name: &str, input: &Value) -> String {
    let field = |key: &str| input.get(key).and_then(Value::as_str).unwrap_or_default();
    let argument = if name == "Bash" {
        field("command").split('\n').next().unwrap_or_default()
    } else {
        field("file_path")
    };
    match argument.char_indices().nth(MAX_INPUT_CHARS) {
        _ if argument.is_empty() => String::new(),
        Some((cut, _)) => format!(" {}…", &argument[..cut]),
        None => format!(" {argument}"),
    }
}

#[derive(Deserialize)]
struct Closing {
    #[serde(rename = "type")]
    kind: Option<String>,
    subtype: Option<String>,
    is_error: Option<bool>,
    total_cost_usd: Option<f64>,
    result: Option<String>,
    permission_denials: Option<Vec<Denial>>,
}

#[derive(Deserialize)]
struct Denial {
    tool_name: Option<String>,
}

/// The closing result of a run; `None` for any other line.
pub(super) fn parse_result(raw: &str) -> Option<RunResult> {
    if !raw.contains(r#""result""#) {
        return None;
    }
    let closing: Closing = serde_json::from_str(raw.trim()).ok()?;
    if closing.kind.as_deref() != Some("result") {
        return None;
    }
    let end = match closing.subtype.as_deref() {
        Some("error_max_budget_usd") => ResultEnd::Budget,
        Some("error_max_turns") => ResultEnd::MaxTurns,
        _ if closing.is_error == Some(true) => ResultEnd::Error,
        _ => ResultEnd::Done,
    };
    let mut denials: Vec<String> = Vec::new();
    for denial in closing.permission_denials.unwrap_or_default() {
        let name = denial.tool_name.unwrap_or_default();
        if !name.is_empty() && !denials.contains(&name) {
            denials.push(name);
        }
    }
    Some(RunResult {
        end,
        cost_usd: closing.total_cost_usd,
        denials,
        text: cap_result(closing.result.unwrap_or_default()),
    })
}

/// Whether a stderr line is the CLI's answer to `--resume` of an unknown session.
pub(super) fn resume_lost(line: &str) -> bool {
    line.trim().starts_with(NO_CONVERSATION)
}
