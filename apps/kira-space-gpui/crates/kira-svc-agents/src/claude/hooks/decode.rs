//! The body of one hook event and the reply that answers it. Only listed fields are kept: the
//! prompt becomes its mail refs, and a background task's command and description are never read.

use std::path::{Path, PathBuf};

use kira_base::json::go_readable;
use kira_wire::harness::{AgentEvent, EventKind};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use super::ClaudeHooks;
use crate::cut::{MAX_REPLY_BYTES, truncate_message, truncate_to};
use crate::error::AgentError;
use crate::headless::{RateLimits, RateWindow};
use crate::mail_ref::mail_refs;
use crate::provider::{HookCodec, HookEvent};

/// The tools that arm a wake-up: a session that armed one waits, so its Stop is not "finished".
const WAKE_TOOLS: [&str; 2] = ["Monitor", "ScheduleWakeup"];

#[derive(Default, Deserialize)]
#[serde(default)]
struct Request {
    hook_event_name: Value,
    session_id: Value,
    cwd: Value,
    tool_name: Value,
    tool_use_id: Value,
    notification_type: Value,
    message: Value,
    source: Value,
    reason: Value,
    last_assistant_message: Value,
    agent_id: Value,
    prompt: Value,
    background_tasks: Option<Vec<Task>>,
}

#[derive(Deserialize)]
struct Task {
    id: Option<String>,
    status: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Window {
    used_percentage: f64,
    resets_at: i64,
}

#[derive(Deserialize)]
struct Windows {
    five_hour: Option<Window>,
    seven_day: Option<Window>,
}

#[derive(Deserialize)]
struct Statusline {
    rate_limits: Option<Windows>,
}

/// The body the status line mode of the shim posts: Kira's own event name around the payload.
#[derive(Deserialize)]
struct Usage {
    statusline: Option<Statusline>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct ToolInput {
    file_path: Option<String>,
    path: Option<String>,
}

#[derive(Deserialize)]
struct Read {
    tool_input: Option<ToolInput>,
}

/// The error says where the body broke, never what it held.
fn parse<T: DeserializeOwned>(body: &[u8]) -> Result<T, AgentError> {
    serde_json::from_slice(body).map_err(|error| {
        AgentError::failed(format!(
            "claude hooks: decode hook: malformed body at line {} column {}",
            error.line(),
            error.column()
        ))
    })
}

fn text(field: &str, value: Value) -> Result<String, AgentError> {
    match value {
        Value::Null => Ok(String::new()),
        Value::String(text) => Ok(text),
        _ => Err(AgentError::failed(format!(
            "claude hooks: decode hook: {field} is not a string"
        ))),
    }
}

fn kind(name: &str) -> Option<EventKind> {
    Some(match name {
        "SessionStart" => EventKind::SESSION_START,
        "SessionEnd" => EventKind::SESSION_END,
        "UserPromptSubmit" => EventKind::USER_PROMPT_SUBMIT,
        "PreToolUse" => EventKind::PRE_TOOL_USE,
        "PostToolUse" | "PostToolUseFailure" => EventKind::POST_TOOL_USE,
        "Notification" => EventKind::NOTIFICATION,
        "Stop" => EventKind::STOP,
        "SubagentStop" => EventKind::SUBAGENT_STOP,
        "PermissionRequest" => EventKind::PERMISSION_REQUEST,
        _ => return None,
    })
}

/// The absolute path a permission request for `Read` or `Grep` asks about; the rest of the tool's
/// input is not read.
fn read_path(tool: &str, body: &[u8]) -> Option<PathBuf> {
    let input = serde_json::from_slice::<Read>(body).ok()?.tool_input?;
    let path = match tool {
        "Read" => input.file_path,
        "Grep" => input.path,
        _ => None,
    }?;
    Path::new(&path).is_absolute().then(|| path.into())
}

fn usage(terminal_id: &str, body: &[u8]) -> Result<Option<HookEvent>, AgentError> {
    let window = |window: Window| RateWindow {
        used_percent: window.used_percentage,
        resets_at: window.resets_at,
    };
    let limits = parse::<Usage>(body)?
        .statusline
        .and_then(|line| line.rate_limits)
        .filter(|limits| limits.five_hour.is_some() || limits.seven_day.is_some())
        .map(|limits| RateLimits {
            five_hour: limits.five_hour.map(window),
            seven_day: limits.seven_day.map(window),
        });
    Ok(limits.map(|limits| HookEvent {
        data: AgentEvent {
            terminal_id: terminal_id.to_owned(),
            event: EventKind::KIRA_USAGE,
            ..AgentEvent::default()
        },
        usage: Some(limits),
        ..HookEvent::default()
    }))
}

/// Running or pending tasks left after a turn; a stopping sub-agent still lists itself.
fn live_background(tasks: &[Task], event: &EventKind, agent_id: &str) -> i64 {
    if *event != EventKind::STOP && *event != EventKind::SUBAGENT_STOP {
        return 0;
    }
    let live = tasks
        .iter()
        .filter(|task| matches!(task.status.as_deref(), Some("running" | "pending")))
        .filter(|task| {
            *event != EventKind::SUBAGENT_STOP || task.id.as_deref().unwrap_or_default() != agent_id
        })
        .count();
    i64::try_from(live).unwrap_or(i64::MAX)
}

impl HookCodec for ClaudeHooks {
    fn decode_hook(&self, terminal_id: &str, body: &[u8]) -> Result<Option<HookEvent>, AgentError> {
        // The CLI cuts text by UTF-16 units, so a text may end in half of a pair.
        let body = go_readable(body);
        let body = body.as_bytes();
        let request: Request = parse(body)?;
        let name = text("hook_event_name", request.hook_event_name)?;
        if name == EventKind::KIRA_USAGE.0 {
            return usage(terminal_id, body);
        }
        let Some(event) = kind(&name) else {
            return Ok(None);
        };
        let tool_name = text("tool_name", request.tool_name)?;
        let mut asked = None;
        if event == EventKind::PERMISSION_REQUEST {
            asked = read_path(&tool_name, body);
            if asked.is_none() {
                return Ok(None);
            }
        }
        let prompt_seen = event == EventKind::USER_PROMPT_SUBMIT && !request.prompt.is_null();
        let refs = match &request.prompt {
            Value::String(prompt) if prompt_seen => mail_refs(prompt),
            _ => Vec::new(),
        };
        let agent_id = text("agent_id", request.agent_id)?;
        let notification_type = text("notification_type", request.notification_type)?;
        let message = text("message", request.message)?;
        let needs_input = event == EventKind::NOTIFICATION
            && match notification_type.as_str() {
                "permission_prompt" | "elicitation_dialog" => true,
                "" => !message.is_empty(),
                _ => false,
            };
        let wakes = agent_id.is_empty()
            && event == EventKind::PRE_TOOL_USE
            && WAKE_TOOLS.contains(&tool_name.as_str());
        let background = live_background(
            request.background_tasks.as_deref().unwrap_or_default(),
            &event,
            &agent_id,
        );
        // Trimmed before the cut, so a later trim keeps the cut's mark at the end.
        let reply = text("last_assistant_message", request.last_assistant_message)?;
        Ok(Some(HookEvent {
            data: AgentEvent {
                terminal_id: terminal_id.to_owned(),
                event,
                session_id: text("session_id", request.session_id)?,
                cwd: text("cwd", request.cwd)?,
                tool_name,
                tool_use_id: text("tool_use_id", request.tool_use_id)?,
                notification_type,
                message: truncate_message(&message).into_owned(),
                source: text("source", request.source)?,
                reason: text("reason", request.reason)?,
                last_assistant_message: truncate_to(reply.trim(), MAX_REPLY_BYTES).into_owned(),
                agent_id,
                background,
            },
            prompt_seen,
            mail_refs: refs,
            wakes,
            needs_input,
            usage: None,
            read_path: asked,
        }))
    }

    /// A Stop is blocked with `text` as the reason, so the agent goes on; a starting session takes
    /// it as context. A read request is only ever allowed: no updated permissions, since an added
    /// directory would also open edits.
    fn encode_answer(&self, event: &HookEvent, text: &str) -> Vec<u8> {
        let body = if event.data.event == EventKind::PERMISSION_REQUEST {
            json!({"hookSpecificOutput": {
                "hookEventName": EventKind::PERMISSION_REQUEST.0,
                "decision": {"behavior": "allow"},
            }})
        } else if event.data.event == EventKind::STOP {
            json!({"decision": "block", "reason": text})
        } else {
            json!({"hookSpecificOutput": {
                "hookEventName": EventKind::SESSION_START.0,
                "additionalContext": text,
            }})
        };
        body.to_string().into_bytes()
    }
}
