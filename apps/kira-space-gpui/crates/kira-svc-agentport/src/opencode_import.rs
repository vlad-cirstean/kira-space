//! What an OpenCode config gives an import.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::LazyLock;

use kira_messages::messages::catalog::backend::{
    CORE_AGENT_PORT_SKIP_BAD_VALUE_BODY, CORE_AGENT_PORT_SKIP_NO_SETTING_BODY,
    CORE_AGENT_PORT_SKIP_NPM_PLUGIN_BODY, CORE_AGENT_PORT_SKIP_PERMISSION_RULE_BODY,
    CORE_AGENT_PORT_SKIP_SERVER_AUTH_BODY,
};
use kira_messages::text::backend::CoreAgentPortNotePermissionOrderBody;
use kira_svc_agents::opencode::port::kira_permissions;
use kira_wire::agentport::Source;
use regex::Regex;
use serde::Deserialize;
use serde_json::Value;

use crate::claude_import::{decoded, text_map, texts};
use crate::import::{Importer, matches, read_json};
use crate::item::{Node, Op};
use crate::read::MAX_SETTINGS;
use crate::servers::NativeServer;
use crate::targets::OPENCODE;

const MAX_MODEL: usize = 200;
const MAX_PLUGIN: usize = 2000;

static MODEL: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^[A-Za-z0-9._-]+/[A-Za-z0-9._:-]+$").ok());
static FILE_PLUGIN: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^file:///[^\s]+$").ok());

#[derive(Default, Deserialize)]
#[serde(default)]
struct Server {
    #[serde(rename = "type")]
    kind: Option<String>,
    #[serde(deserialize_with = "texts")]
    command: Option<Vec<String>>,
    #[serde(deserialize_with = "text_map")]
    environment: Option<BTreeMap<String, String>>,
    url: Option<String>,
    #[serde(deserialize_with = "text_map")]
    headers: Option<BTreeMap<String, String>>,
    enabled: Option<bool>,
}

impl Importer {
    pub(crate) fn opencode_config(&mut self, path: &Path, source: &mut Source) {
        let wanted = ["mcp", "permission", "model", "plugin"];
        let Some(top) = read_json(path, MAX_SETTINGS, &wanted, source) else {
            return;
        };
        self.opencode_servers(&top.found);
        if let Some(raw) = top.found.get("permission") {
            self.opencode_permission(raw);
        }
        self.opencode_model(&top.found);
        self.opencode_plugins(&top.found);
        for key in top.others.iter().filter(|key| *key != "$schema") {
            self.skip_key(key, CORE_AGENT_PORT_SKIP_NO_SETTING_BODY.text());
        }
    }

    fn opencode_servers(&mut self, found: &BTreeMap<String, String>) {
        let servers: BTreeMap<String, Value> = decoded(found, "mcp").unwrap_or_default();
        for (name, value) in servers {
            let id = format!("mcp/{name}");
            let bad = CORE_AGENT_PORT_SKIP_BAD_VALUE_BODY.text();
            // `"oauth": false` turns the sign-in off; any other value, `null` too, is one.
            let oauth = value.get("oauth");
            let oauth = oauth.is_some_and(|oauth| *oauth != Value::Bool(false));
            let server: Result<Option<Server>, _> = serde_json::from_value(value);
            let Ok(server) = server.map(Option::unwrap_or_default) else {
                self.skip(&id, "mcp", bad);
                continue;
            };
            if oauth {
                self.skip(&id, "mcp", CORE_AGENT_PORT_SKIP_SERVER_AUTH_BODY.text());
                continue;
            }
            let mut native = NativeServer {
                disabled: server.enabled == Some(false),
                ..NativeServer::default()
            };
            let url = server.url.unwrap_or_default();
            let mut command = server.command.unwrap_or_default().into_iter();
            match (server.kind.as_deref(), command.next()) {
                (Some("remote"), _) if !url.is_empty() => {
                    native.url = url;
                    native.headers = server.headers.unwrap_or_default();
                }
                (Some("local"), Some(program)) => {
                    native.command = program;
                    native.args = command.collect();
                    native.env = server.environment.unwrap_or_default();
                }
                _ => {
                    self.skip(&id, "mcp", bad);
                    continue;
                }
            }
            self.server(&name, &native);
        }
    }

    fn opencode_permission(&mut self, raw: &str) {
        let permissions = kira_permissions(raw);
        for entry in &permissions.allow {
            self.permission("allow", entry);
        }
        for entry in &permissions.deny {
            self.permission("deny", entry);
        }
        for key in &permissions.skipped {
            self.skip_key(key, CORE_AGENT_PORT_SKIP_PERMISSION_RULE_BODY.text());
        }
        for key in &permissions.mixed {
            let note = CoreAgentPortNotePermissionOrderBody { key };
            self.notes.push(note.to_string());
        }
    }

    fn opencode_model(&mut self, found: &BTreeMap<String, String>) {
        if !found.contains_key("model") {
            return;
        }
        let id = "opencode/model";
        let model: Option<String> = decoded(found, "model");
        let model = model.filter(|model| model.len() <= MAX_MODEL && matches(&MODEL, model));
        let Some(model) = model else {
            self.skip(id, "model", CORE_AGENT_PORT_SKIP_BAD_VALUE_BODY.text());
            return;
        };
        let op = Op::set(&[OPENCODE, "model"], Node::Text(model));
        self.add(id, "model", vec![op], Vec::new(), Vec::new());
    }

    fn opencode_plugins(&mut self, found: &BTreeMap<String, String>) {
        let plugins: Vec<Option<String>> = decoded(found, "plugin").unwrap_or_default();
        for plugin in plugins {
            let plugin = plugin.unwrap_or_default();
            let id = format!("opencode/plugin/{plugin}");
            if plugin.len() > MAX_PLUGIN || !matches(&FILE_PLUGIN, &plugin) {
                self.skip(&id, "plugin", CORE_AGENT_PORT_SKIP_NPM_PLUGIN_BODY.text());
                continue;
            }
            let op = Op::append(&[OPENCODE, "plugins"], Node::Text(plugin));
            self.add(&id, "plugin", vec![op], Vec::new(), Vec::new());
        }
    }
}
