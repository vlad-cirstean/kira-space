//! This CLI's hooks: the settings document, the shim every hook runs, and the launch environment.

mod decode;

use std::collections::BTreeMap;
use std::path::Path;

use kira_base::digest::sha256_hex;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::claude::env::mcp_tool_timeout;
use crate::error::AgentError;
use crate::hooks::{
    Composed, HookFile, HookHost, HookLaunch, HookPaths, SOCKET_ENV, TERMINAL_ENV, TOKEN_ENV,
};

/// Over this the event is dropped; a lost `PostToolUse` is tolerated, as a Stop resets the state.
const BODY_LIMIT: usize = 4 << 20;
const SHIM: &str = include_str!("hooks/shim.sh");
const SHIM_FILE: &str = "hook";
const SETTINGS_FILE: &str = "hooks.json";
const HOOK_TIMEOUT_SECONDS: u32 = 5;
/// Every event wired to the shim; the payload says which one fired.
const EVENTS: [&str; 10] = [
    "SessionStart",
    "SessionEnd",
    "PreToolUse",
    "PostToolUse",
    "PostToolUseFailure",
    "Notification",
    "Stop",
    "UserPromptSubmit",
    "SubagentStop",
    "PermissionRequest",
];

pub(super) fn host() -> Option<&'static dyn HookHost> {
    Some(&ClaudeHooks)
}

struct ClaudeHooks;

#[derive(Serialize)]
struct HookCommand<'a> {
    r#type: &'static str,
    command: &'a str,
    timeout: u32,
}

/// No matcher, so the entry takes every tool.
#[derive(Serialize)]
struct Matcher<'a> {
    hooks: [HookCommand<'a>; 1],
}

#[derive(Serialize, Deserialize)]
struct StatusLine {
    r#type: String,
    command: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    padding: Option<i64>,
    #[serde(
        default,
        rename = "refreshInterval",
        skip_serializing_if = "Option::is_none"
    )]
    refresh_interval: Option<i64>,
}

#[derive(Serialize)]
struct Permissions {
    #[serde(rename = "additionalDirectories")]
    additional_directories: Vec<String>,
}

#[derive(Serialize)]
struct Document<'a> {
    hooks: BTreeMap<&'static str, [Matcher<'a>; 1]>,
    #[serde(rename = "statusLine", skip_serializing_if = "Option::is_none")]
    status_line: Option<StatusLine>,
    #[serde(skip_serializing_if = "Option::is_none")]
    permissions: Option<Permissions>,
}

fn failed(why: &str) -> AgentError {
    AgentError::failed(format!("claude hooks: {why}"))
}

/// `path` as one shell word. Refused when a quote or a line break would end the word.
fn quoted(path: &Path) -> Result<String, AgentError> {
    match path.to_str() {
        Some(text) if !text.contains(['\'', '\n']) => Ok(format!("'{text}'")),
        _ => Err(failed(&format!("path cannot be quoted: {path:?}"))),
    }
}

fn matcher(shim: &str) -> Matcher<'_> {
    Matcher {
        hooks: [HookCommand {
            r#type: "command",
            command: shim,
            timeout: HOOK_TIMEOUT_SECONDS,
        }],
    }
}

/// The status line Kira installs: the usage feed around the user's own.
fn wrapped_status_line(shim: &str, user: Option<&StatusLine>) -> StatusLine {
    StatusLine {
        r#type: "command".to_owned(),
        command: format!("{shim} statusline"),
        padding: user.and_then(|user| user.padding),
        refresh_interval: user.and_then(|user| user.refresh_interval),
    }
}

fn pretty(value: &impl Serialize) -> Result<Vec<u8>, AgentError> {
    serde_json::to_vec_pretty(value).map_err(|_| failed("settings cannot be encoded"))
}

fn document(shim: &str, status_line: bool, add_dirs: Vec<String>) -> Result<Vec<u8>, AgentError> {
    pretty(&Document {
        hooks: EVENTS
            .into_iter()
            .map(|event| (event, [matcher(shim)]))
            .collect(),
        status_line: status_line.then(|| wrapped_status_line(shim, None)),
        permissions: (!add_dirs.is_empty()).then_some(Permissions {
            additional_directories: add_dirs,
        }),
    })
}

/// The settings file of one terminal.
fn settings_name(terminal_id: &str) -> String {
    format!(
        "settings-{}.json",
        &sha256_hex(terminal_id.as_bytes())[..12]
    )
}

/// `slot` as an object, made one when it is absent or null. An error never quotes the document.
fn object<'a>(slot: &'a mut Value, name: &str) -> Result<&'a mut Map<String, Value>, AgentError> {
    if slot.is_null() {
        *slot = Value::Object(Map::new());
    }
    slot.as_object_mut()
        .ok_or_else(|| failed(&format!("settings {name} is not an object")))
}

fn list<'a>(slot: &'a mut Value, name: &str) -> Result<&'a mut Vec<Value>, AgentError> {
    if slot.is_null() {
        *slot = Value::Array(Vec::new());
    }
    slot.as_array_mut()
        .ok_or_else(|| failed(&format!("settings {name} is not a list")))
}

type Variables = Vec<(String, String)>;

/// Puts Kira's hooks, folders and status line into `config`, the settings Kira already wrote: a
/// second `--settings` would not be read. Returns the document and the variables it adds.
fn merge(
    config: &[u8],
    shim: &str,
    launch: &HookLaunch,
    add_dirs: Vec<String>,
) -> Result<(Vec<u8>, Variables), AgentError> {
    let mut doc: Map<String, Value> =
        serde_json::from_slice(config).map_err(|_| failed("settings are not a JSON object"))?;
    let entry =
        serde_json::to_value(matcher(shim)).map_err(|_| failed("hook cannot be encoded"))?;
    let hooks = object(doc.entry("hooks").or_insert(Value::Null), "hooks")?;
    for event in EVENTS {
        // Kira's hook goes before the user's.
        list(hooks.entry(event).or_insert(Value::Null), event)?.insert(0, entry.clone());
    }
    if !add_dirs.is_empty() {
        let permissions = object(
            doc.entry("permissions").or_insert(Value::Null),
            "permissions",
        )?;
        let have = list(
            permissions
                .entry("additionalDirectories")
                .or_insert(Value::Null),
            "additionalDirectories",
        )?;
        for dir in add_dirs {
            let dir = Value::String(dir);
            if !have.contains(&dir) {
                have.push(dir);
            }
        }
    }
    let mut env = Vec::new();
    if launch.status_line {
        let user = doc
            .get("statusLine")
            .and_then(|value| StatusLine::deserialize(value).ok())
            .filter(|user| user.r#type == "command" && !user.command.is_empty());
        let wrapped = serde_json::to_value(wrapped_status_line(shim, user.as_ref()))
            .map_err(|_| failed("status line cannot be encoded"))?;
        doc.insert("statusLine".to_owned(), wrapped);
        if let Some(user) = user
            && !user.command.contains('\0')
        {
            env.push(("KIRA_USER_STATUSLINE".to_owned(), user.command));
        }
    }
    Ok((pretty(&doc)?, env))
}

impl HookHost for ClaudeHooks {
    fn body_limit(&self) -> usize {
        BODY_LIMIT
    }

    fn files(&self, paths: &HookPaths) -> Result<Vec<HookFile>, AgentError> {
        if paths.curl.is_none() {
            return Err(failed("curl not found; hooks cannot report"));
        }
        let shim = quoted(&paths.dir.join(SHIM_FILE))?;
        quoted(&paths.dir.join(SETTINGS_FILE))?;
        Ok(vec![
            HookFile {
                name: SHIM_FILE.to_owned(),
                mode: 0o700,
                data: SHIM.as_bytes().to_vec(),
            },
            HookFile {
                name: SETTINGS_FILE.to_owned(),
                mode: 0o600,
                data: document(&shim, false, Vec::new())?,
            },
        ])
    }

    fn settings_file(&self) -> &'static str {
        SETTINGS_FILE
    }

    fn outlives_app(&self) -> bool {
        true
    }

    fn merges_config(&self) -> bool {
        true
    }

    fn compose(&self, launch: &HookLaunch, paths: &HookPaths) -> Result<Composed, AgentError> {
        let shim = quoted(&paths.dir.join(SHIM_FILE))?;
        let socket = paths
            .socket
            .to_str()
            .ok_or_else(|| failed("the socket path is not text"))?;
        let (name, value) = mcp_tool_timeout();
        let mut env = vec![
            (TERMINAL_ENV.to_owned(), launch.terminal_id.clone()),
            (SOCKET_ENV.to_owned(), socket.to_owned()),
            (TOKEN_ENV.to_owned(), launch.token.clone()),
            (
                name.to_string_lossy().into_owned(),
                value.to_string_lossy().into_owned(),
            ),
        ];
        // Found once, so the session's `PATH` cannot change the binary on this machine.
        if let Some(curl) = paths.curl.as_deref().and_then(Path::to_str) {
            env.push(("KIRA_AGENT_CURL".to_owned(), curl.to_owned()));
        }
        let add_dirs: Vec<String> = launch
            .add_dirs
            .iter()
            .map(|dir| dir.to_string_lossy().into_owned())
            .collect();
        let mut composed = Composed {
            files: Vec::new(),
            config: None,
            command: launch.command.clone(),
            env,
        };
        if let Some(config) = &launch.config {
            let (merged, extra) = merge(config, &shim, launch, add_dirs)?;
            composed.config = Some(merged);
            composed.env.extend(extra);
            return Ok(composed);
        }
        let settings = if launch.status_line || !add_dirs.is_empty() {
            let name = settings_name(&launch.terminal_id);
            let quoted = quoted(&paths.dir.join(&name))?;
            composed.files.push(HookFile {
                name,
                mode: 0o600,
                data: document(&shim, launch.status_line, add_dirs)?,
            });
            quoted
        } else {
            quoted(&paths.dir.join(SETTINGS_FILE))?
        };
        composed.command = format!("{} --settings {settings}", launch.command);
        Ok(composed)
    }

    fn is_stale(&self, name: &str, keep: &[String]) -> bool {
        name.starts_with("settings-")
            && name.ends_with(".json")
            && !keep.iter().any(|id| settings_name(id) == name)
    }
}

#[cfg(test)]
mod tests;
