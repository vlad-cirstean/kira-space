//! This CLI's hooks: a plugin it loads from a config folder of Kira's, and what the plugin posts.

use kira_base::json::go_readable;
use kira_wire::harness::{AgentEvent, EventKind};
use serde::Deserialize;
use serde_json::json;

use crate::cut::truncate_message;
use crate::error::AgentError;
use crate::hooks::{
    Composed, HookFile, HookHost, HookLaunch, HookPaths, SOCKET_ENV, TERMINAL_ENV, TOKEN_ENV,
};
use crate::opencode::facts::HOOK_CONFIG_DIR_ENV;
use crate::provider::{HookCodec, HookEvent};

const BODY_LIMIT: usize = 64 << 10;
const PLUGIN: &str = include_str!("../../../../../../internal/harness/opencode/hooks/plugin.js");
/// The CLI loads every file of `plugin/` in its config folder, so no config file is written.
const PLUGIN_FILE: &str = "plugin/kira.js";

pub(super) fn host() -> Option<&'static dyn HookHost> {
    Some(&OpencodeHooks)
}

struct OpencodeHooks;

#[derive(Default, Deserialize)]
#[serde(default)]
struct Request {
    r#type: String,
    #[serde(rename = "sessionID")]
    session_id: String,
    tool: String,
    message: String,
}

fn kind(name: &str) -> Option<EventKind> {
    Some(match name {
        "session.created" | "session.compacting" => EventKind::SESSION_START,
        "session.idle" => EventKind::STOP,
        "session.deleted" => EventKind::SESSION_END,
        "tool.execute.before" => EventKind::PRE_TOOL_USE,
        "tool.execute.after" => EventKind::POST_TOOL_USE,
        "permission.updated" => EventKind::NOTIFICATION,
        "message.updated" => EventKind::USER_PROMPT_SUBMIT,
        _ => return None,
    })
}

impl HookCodec for OpencodeHooks {
    fn decode_hook(&self, terminal_id: &str, body: &[u8]) -> Result<Option<HookEvent>, AgentError> {
        // The error says where the body broke, never what it held.
        // The plugin is JavaScript: a cut text may end in half of a surrogate pair.
        let request: Request = serde_json::from_str(&go_readable(body)).map_err(|error| {
            AgentError::failed(format!(
                "opencode hooks: decode hook: malformed body at line {} column {}",
                error.line(),
                error.column()
            ))
        })?;
        let Some(event) = kind(&request.r#type) else {
            return Ok(None);
        };
        let needs_input = event == EventKind::NOTIFICATION;
        let source = if request.r#type == "session.compacting" {
            "compact"
        } else {
            ""
        };
        Ok(Some(HookEvent {
            data: AgentEvent {
                terminal_id: terminal_id.to_owned(),
                event,
                session_id: request.session_id,
                tool_name: request.tool,
                message: truncate_message(&request.message).into_owned(),
                source: source.to_owned(),
                ..AgentEvent::default()
            },
            needs_input,
            ..HookEvent::default()
        }))
    }

    /// The text the plugin reads: the next prompt after a turn end, or compaction context.
    fn encode_answer(&self, _event: &HookEvent, text: &str) -> Vec<u8> {
        json!({ "text": text }).to_string().into_bytes()
    }
}

impl HookHost for OpencodeHooks {
    fn body_limit(&self) -> usize {
        BODY_LIMIT
    }

    fn files(&self, _paths: &HookPaths) -> Result<Vec<HookFile>, AgentError> {
        Ok(vec![HookFile {
            name: PLUGIN_FILE.to_owned(),
            mode: 0o600,
            data: PLUGIN.as_bytes().to_vec(),
        }])
    }

    fn settings_file(&self) -> &'static str {
        PLUGIN_FILE
    }

    /// The CLI grants extra folders in its own config, so `add_dirs` is not used.
    fn compose(&self, launch: &HookLaunch, paths: &HookPaths) -> Result<Composed, AgentError> {
        let text = |path: &std::path::Path| {
            path.to_str()
                .map(str::to_owned)
                .ok_or_else(|| AgentError::failed("opencode hooks: a hook path is not text"))
        };
        Ok(Composed {
            files: Vec::new(),
            config: None,
            command: launch.command.clone(),
            env: vec![
                (TERMINAL_ENV.to_owned(), launch.terminal_id.clone()),
                (SOCKET_ENV.to_owned(), text(&paths.socket)?),
                (TOKEN_ENV.to_owned(), launch.token.clone()),
                (HOOK_CONFIG_DIR_ENV.to_owned(), text(&paths.dir)?),
            ],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_cut_inside_an_emoji_still_decodes() {
        let body = br#"{"type":"session.idle","message":"done \ud83d"}"#;
        let event = OpencodeHooks
            .decode_hook("term-1", body)
            .ok()
            .flatten()
            .expect("a tracked event");
        assert_eq!(event.data.message, "done \u{fffd}");
    }
}
