//! The export to Claude: its settings file merged with what a launch would pass, and its MCP
//! servers for `claude mcp add-json`.

use std::collections::BTreeMap;
use std::path::Path;

use kira_messages::messages::catalog::backend::CORE_AGENT_PORT_EXPORT_PLAINTEXT_BODY;
use kira_messages::text::backend::{
    CoreAgentPortExportEnvNoExpansionBody, CoreAgentPortNotJSONBody,
};
use kira_svc_agents::mcp::{McpServer, program_name, url_host};
use kira_svc_agents::provider::{LaunchKind, NativeConfig, Provider};
use kira_svc_agents::user_servers::{LIST_TTL, PRESENCE_TTL, UserServers};
use kira_wire::agentport::ExportServer;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio_util::sync::CancellationToken;

use crate::classify::{Place, classify, has_secret};
use crate::error::PortError;
use crate::export::{Dialect, ExportPlan, Exporter, Planned, PlannedServer};
use crate::files::{SETTINGS_MODE, resolve_target};
use crate::jsonc::{Edit, JsonError};
use crate::names::to_claude_refs;
use crate::port::Port;
use crate::read::MAX_SETTINGS;
use crate::targets::{CLAUDE, ROLE_MCP, ROLE_SETTINGS, Targets};

const DIALECT: Dialect = Dialect {
    refs: to_claude_refs,
    agent: "Claude",
};

/// The variable that moves Claude's config folder.
const CONFIG_DIR: &str = "CLAUDE_CONFIG_DIR";

#[derive(Default, Deserialize)]
#[serde(default)]
struct Rendered {
    model: String,
    permissions: Option<Permissions>,
    hooks: BTreeMap<String, Vec<Group>>,
    #[serde(rename = "statusLine")]
    status_line: Option<Value>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Permissions {
    allow: Vec<String>,
    deny: Vec<String>,
    #[serde(rename = "defaultMode")]
    default_mode: String,
}

#[derive(Default, Deserialize, Serialize)]
#[serde(default)]
struct Group {
    #[serde(skip_serializing_if = "String::is_empty")]
    matcher: String,
    hooks: Vec<Hook>,
}

#[derive(Default, Deserialize, Serialize)]
#[serde(default)]
struct Hook {
    #[serde(rename = "type")]
    kind: String,
    command: String,
    timeout: i64,
}

/// `claude mcp add-json`'s input, its keys in this order.
#[derive(Serialize)]
struct ServerDocument<'a> {
    #[serde(rename = "type")]
    kind: &'static str,
    #[serde(skip_serializing_if = "str::is_empty")]
    url: &'a str,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    headers: &'a BTreeMap<String, String>,
    #[serde(skip_serializing_if = "str::is_empty")]
    command: &'a str,
    #[serde(skip_serializing_if = "<[String]>::is_empty")]
    args: &'a [String],
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    env: &'a BTreeMap<String, String>,
}

/// Compact JSON text; the values here always serialize.
fn json(value: &impl Serialize) -> Result<String, PortError> {
    serde_json::to_string(value).map_err(PortError::failed)
}

/// The refusal of a file that is no JSON object.
pub(crate) fn edit_error(path: &Path, error: JsonError) -> PortError {
    let file = path.file_name().unwrap_or(path.as_os_str());
    let file = file.to_string_lossy();
    match error {
        JsonError::NotJson => {
            PortError::BadRequest(CoreAgentPortNotJSONBody { file: &file }.to_string())
        }
        JsonError::Shape | JsonError::Mismatch => {
            PortError::Failed(format!("agentport: edit {file}: {error}"))
        }
    }
}

/// Whether the file already has a hook of `event` with this matcher and command.
fn has_hook(edit: &Edit, event: &str, matcher: &str, command: &str) -> bool {
    let groups = edit.get(&["hooks", event]);
    let groups = groups.as_ref().and_then(Value::as_array);
    let text = |value: &Value, key: &str| value.get(key).and_then(Value::as_str).map(str::to_owned);
    groups.into_iter().flatten().any(|group| {
        let hooks = group.get("hooks").and_then(Value::as_array);
        text(group, "matcher").unwrap_or_default() == matcher
            && hooks
                .into_iter()
                .flatten()
                .any(|hook| text(hook, "command").as_deref() == Some(command))
    })
}

/// The merged settings file: the app's keys set, lists joined, nothing of the user's removed.
fn merge(
    edit: &mut Edit,
    path: &Path,
    rendered: Rendered,
    env: &[(String, String)],
    exporter: &mut Exporter,
) -> Result<(), PortError> {
    let failed = |error| edit_error(path, error);
    if !rendered.model.is_empty() {
        let model = json(&rendered.model)?;
        edit.set(&["model"], &model).map_err(failed)?;
    }
    if let Some(permissions) = &rendered.permissions {
        if !permissions.default_mode.is_empty() {
            let mode = json(&permissions.default_mode)?;
            edit.set(&["permissions", "defaultMode"], &mode)
                .map_err(failed)?;
        }
        for (key, entries) in [("allow", &permissions.allow), ("deny", &permissions.deny)] {
            for entry in entries {
                let entry = json(entry)?;
                edit.append(&["permissions", key], &entry).map_err(failed)?;
            }
        }
    }
    for (event, groups) in &rendered.hooks {
        for group in groups {
            let command = group.hooks.first().map_or("", |hook| &hook.command);
            if !has_hook(edit, event, &group.matcher, command) {
                let group = json(group)?;
                edit.append(&["hooks", event], &group).map_err(failed)?;
            }
        }
    }
    if let Some(mut line) = rendered.status_line {
        line.sort_all_objects();
        let line = json(&line)?;
        edit.set(&["statusLine"], &line).map_err(failed)?;
    }
    for (name, value) in env {
        let what = format!("env.{name}");
        if has_secret(&classify(Place::Env(name), value)) {
            exporter.skip(&what, CORE_AGENT_PORT_EXPORT_PLAINTEXT_BODY.text());
        } else if value.replace("$${", "").contains("${") {
            let reason = CoreAgentPortExportEnvNoExpansionBody { name };
            exporter.skip(&what, reason.to_string());
        } else {
            let value = json(&value.replace("$${", "${"))?;
            edit.set(&["env", name], &value).map_err(failed)?;
        }
    }
    Ok(())
}

/// Fills `file` with the merge of `native` into it.
fn patch_settings(
    file: &mut Planned,
    native: &NativeConfig,
    exporter: &mut Exporter,
) -> Result<(), PortError> {
    let mut rendered = Rendered::default();
    for found in native.files.iter().filter(|f| f.role == ROLE_SETTINGS) {
        rendered = serde_json::from_slice(&found.data).map_err(PortError::failed)?;
    }
    let failed = |error| edit_error(&file.path, error);
    let before = std::str::from_utf8(&file.before).map_err(|_| failed(JsonError::NotJson))?;
    let mut edit = Edit::new(before).map_err(failed)?;
    merge(&mut edit, &file.path, rendered, &native.env, exporter)?;
    file.after = edit.finish().map_err(failed)?.into_bytes();
    Ok(())
}

impl Port {
    /// Plans the settings file and the servers; gives whether the CLI is missing.
    pub(crate) async fn export_claude(
        &self,
        cancel: &CancellationToken,
        provider: &dyn Provider,
        targets: &Targets,
        folder: &Path,
        exporter: &mut Exporter,
        plan: &mut ExportPlan,
    ) -> Result<bool, PortError> {
        let host = provider
            .settings_host()
            .ok_or_else(|| PortError::unknown_provider(CLAUDE))?;
        let settings = self.typed_settings(CLAUDE)?;
        let native = host
            .render_settings(&settings, LaunchKind::Interactive)
            .map_err(PortError::failed)?;
        if let Some(path) = targets.path(ROLE_SETTINGS) {
            let mut file = self.planned(ROLE_SETTINGS, path, SETTINGS_MODE, MAX_SETTINGS)?;
            patch_settings(&mut file, &native, exporter)?;
            plan.files.push(file);
        }
        plan.claude_main = targets.path(ROLE_MCP).map(resolve_target).transpose()?;
        if let Some(dir) = &targets.config_dir {
            let dir = dir.to_string_lossy().into_owned();
            plan.cli_env = vec![(CONFIG_DIR.to_owned(), dir)];
        }
        let missing = provider.installer().status().path.is_empty();
        if settings.mcp.is_empty() {
            return Ok(missing);
        }
        let mut existing = Vec::new();
        if !missing {
            // Without a list every server reads as new, and the CLI replaces it all the same.
            let lists = UserServers::new(self.options.clock.clone(), LIST_TTL, PRESENCE_TTL);
            let environ = self.options.environ.clone();
            let listed = lists
                .refresh(cancel, provider, provider.list_command(), environ, folder)
                .await;
            existing = listed.unwrap_or_default();
        }
        for server in &settings.mcp {
            let Some(converted) = exporter.server(server, DIALECT) else {
                continue;
            };
            let replaces = existing.iter().any(|known| known.name == server.name);
            plan.servers
                .push(planned_server(server, &converted, replaces)?);
        }
        Ok(missing)
    }
}

fn planned_server(
    server: &McpServer,
    converted: &McpServer,
    replaces: bool,
) -> Result<PlannedServer, PortError> {
    let (kind, transport, target) = if server.url.is_empty() {
        ("stdio", "stdio", program_name(&server.command))
    } else {
        ("http", "http", url_host(&server.url))
    };
    let document = json(&ServerDocument {
        kind,
        url: &converted.url,
        headers: &converted.headers,
        command: &converted.command,
        args: &converted.args,
        env: &converted.env,
    })?;
    let action = if replaces { "replace" } else { "add" };
    Ok(PlannedServer {
        row: ExportServer {
            name: server.name.clone(),
            action: action.to_owned(),
            transport: transport.to_owned(),
            target,
        },
        document,
    })
}
