//! The CLI's settings file from the app's settings.

use std::collections::BTreeMap;
use std::path::Path;

use kira_messages::messages::catalog::backend::{
    CORE_AGENT_SETTINGS_KIRA_ADDS_HOOKS_BODY, CORE_AGENT_SETTINGS_KIRA_ADDS_MCP_BODY,
    CORE_AGENT_SETTINGS_KIRA_ADDS_STATUS_LINE_BODY,
};
use serde::{Deserialize, Serialize};

use crate::claude::{hermetic, servers};
use crate::error::AgentError;
use crate::provider::{AgentSettings, LaunchKind, NativeConfig, NativeFile};

/// The `claude` section of `settings.yaml`.
pub(super) const SCHEMA: &str = include_str!("settings.schema.json");

/// The seconds of a hook that names none.
const HOOK_TIMEOUT: i64 = 60;

#[derive(Default, Deserialize)]
#[serde(default)]
struct Section {
    model: Option<String>,
    permission_mode: Option<String>,
    status_line: Option<StatusLine>,
    hooks: Option<BTreeMap<String, SectionHook>>,
}

#[derive(Deserialize)]
struct StatusLine {
    command: Option<String>,
    padding: Option<i64>,
    refresh_interval: Option<i64>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct SectionHook {
    event: Option<String>,
    matcher: Option<String>,
    command: Option<String>,
    timeout: Option<i64>,
}

#[derive(Default, Serialize)]
struct Document {
    #[serde(skip_serializing_if = "Option::is_none")]
    model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    permissions: Option<Permissions>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    hooks: BTreeMap<String, Vec<HookMatcher>>,
    #[serde(rename = "statusLine", skip_serializing_if = "Option::is_none")]
    status_line: Option<StatusLineDoc>,
    #[serde(rename = "claudeMdExcludes", skip_serializing_if = "Vec::is_empty")]
    claude_md_excludes: Vec<String>,
}

#[derive(Serialize)]
struct Permissions {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    allow: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    deny: Vec<String>,
    #[serde(rename = "defaultMode", skip_serializing_if = "String::is_empty")]
    default_mode: String,
}

#[derive(Serialize)]
struct HookMatcher {
    #[serde(skip_serializing_if = "String::is_empty")]
    matcher: String,
    hooks: Vec<HookCommand>,
}

#[derive(Serialize)]
struct HookCommand {
    #[serde(rename = "type")]
    kind: &'static str,
    command: String,
    timeout: i64,
}

#[derive(Serialize)]
struct StatusLineDoc {
    #[serde(rename = "type")]
    kind: &'static str,
    command: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    padding: Option<i64>,
    #[serde(rename = "refreshInterval", skip_serializing_if = "Option::is_none")]
    refresh_interval: Option<i64>,
}

impl Document {
    fn hook(&mut self, event: String, matcher: String, command: String, timeout: i64) {
        let timeout = if timeout == 0 { HOOK_TIMEOUT } else { timeout };
        self.hooks.entry(event).or_default().push(HookMatcher {
            matcher,
            hooks: vec![HookCommand {
                kind: "command",
                command,
                timeout,
            }],
        });
    }

    fn is_empty(&self) -> bool {
        self.model.is_none()
            && self.permissions.is_none()
            && self.hooks.is_empty()
            && self.status_line.is_none()
            && self.claude_md_excludes.is_empty()
    }
}

/// Every launch kind gets the owner's rules and permission mode; the status line is for a terminal
/// only. `home` locates what a hermetic launch excludes.
pub(super) fn render(
    settings: &AgentSettings,
    kind: LaunchKind,
    home: Option<&Path>,
) -> Result<NativeConfig, AgentError> {
    let section = if settings.section.is_empty() {
        Section::default()
    } else {
        serde_json::from_str(&settings.section)
            .map_err(|error| AgentError::failed(format!("claude: settings section: {error}")))?
    };
    let mut out = NativeConfig::default();
    if !settings.mcp.is_empty() {
        out.files.push(NativeFile {
            role: "mcp".to_owned(),
            name: "mcp.json".to_owned(),
            data: servers::mcp_config(&settings.mcp)?,
            inline: false,
        });
    }
    let document = document(settings, section, kind, home);
    if !document.is_empty() {
        let data = serde_json::to_vec(&document)
            .map_err(|error| AgentError::failed(format!("claude: encode settings: {error}")))?;
        out.files.push(NativeFile {
            role: "settings".to_owned(),
            name: "settings.json".to_owned(),
            data,
            inline: false,
        });
    }
    out.env = settings
        .env
        .iter()
        .map(|(name, value)| (name.clone(), value.clone()))
        .collect();
    Ok(out)
}

fn document(
    settings: &AgentSettings,
    section: Section,
    kind: LaunchKind,
    home: Option<&Path>,
) -> Document {
    let mut out = Document {
        model: section.model.filter(|model| !model.is_empty()),
        ..Document::default()
    };
    if settings.hermetic {
        out.claude_md_excludes = hermetic::home_claude_md(home);
    }
    let default_mode = section.permission_mode.unwrap_or_default();
    if !settings.allow.is_empty() || !settings.deny.is_empty() || !default_mode.is_empty() {
        out.permissions = Some(Permissions {
            allow: settings.allow.clone(),
            deny: settings.deny.clone(),
            default_mode,
        });
    }
    if kind == LaunchKind::Interactive
        && let Some(status) = section.status_line
    {
        out.status_line = Some(StatusLineDoc {
            kind: "command",
            command: status.command.unwrap_or_default(),
            padding: status.padding,
            refresh_interval: status.refresh_interval,
        });
    }
    for hook in &settings.hooks {
        out.hook(
            hook.event.0.to_string(),
            hook.matcher.clone(),
            hook.command.clone(),
            hook.timeout_sec,
        );
    }
    for hook in section.hooks.unwrap_or_default().into_values() {
        out.hook(
            hook.event.unwrap_or_default(),
            hook.matcher.unwrap_or_default(),
            hook.command.unwrap_or_default(),
            hook.timeout.unwrap_or_default(),
        );
    }
    out
}

/// What Kira adds beside the user's settings, for the settings view.
pub(super) fn kira_adds() -> Vec<String> {
    [
        CORE_AGENT_SETTINGS_KIRA_ADDS_HOOKS_BODY,
        CORE_AGENT_SETTINGS_KIRA_ADDS_MCP_BODY,
        CORE_AGENT_SETTINGS_KIRA_ADDS_STATUS_LINE_BODY,
    ]
    .map(|message| message.text().to_owned())
    .to_vec()
}
