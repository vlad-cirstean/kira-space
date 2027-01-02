//! What a Claude Code config gives an import. The login keys are listed once, as `LOGIN_KEYS`:
//! guard N34 allows `apiKeyHelper` there only.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::LazyLock;

use kira_messages::messages::catalog::backend::{
    CORE_AGENT_PORT_SKIP_BAD_NAME_BODY, CORE_AGENT_PORT_SKIP_BAD_VALUE_BODY,
    CORE_AGENT_PORT_SKIP_NO_SETTING_BODY, CORE_AGENT_PORT_SKIP_NOT_TEXT_BODY,
    CORE_AGENT_PORT_SKIP_SERVER_AUTH_BODY,
};
use kira_messages::text::backend::{
    CoreAgentPortSkipHookEventBody, CoreAgentPortSkipHookTypeBody, CoreAgentPortSkipKiraNameBody,
    CoreAgentPortSkipTransportBody,
};
use kira_svc_agentcfg::{event_kind, neutral_event};
use kira_svc_agents::provider::Provider;
use kira_wire::agentport::Source;
use kira_wire::harness::EventKind;
use regex::Regex;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer};
use serde_json::Value;

use crate::classify::Place;
use crate::import::{Importer, matches, read_json};
use crate::item::{Node, Op};
use crate::names::sanitize;
use crate::read::{MAX_MAIN, MAX_SETTINGS};
use crate::servers::{NativeServer, env_name};
use crate::targets::CLAUDE;

/// Keys that stay with Claude Code: never imported, never listed.
const LOGIN_KEYS: [&str; 5] = [
    "apiKeyHelper",
    "awsAuthRefresh",
    "awsCredentialExport",
    "otelHeadersHelper",
    "forceLoginMethod",
];
const PERMISSION_MODES: [&str; 6] = [
    "acceptEdits",
    "auto",
    "bypassPermissions",
    "manual",
    "dontAsk",
    "plan",
];
const MAX_TIMEOUT: i64 = 600;
const MAX_ENTRY: usize = 500;
const MAX_COMMAND: usize = 8192;

static MODEL: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^[A-Za-z0-9._:/\[\]-]{1,100}$").ok());

/// The event names the `claude` settings section accepts, from its schema.
pub(crate) fn hook_events(provider: &dyn Provider) -> Vec<String> {
    let schema = provider
        .settings_host()
        .and_then(|host| serde_json::from_str::<Value>(host.settings_schema()).ok());
    let events = schema.as_ref().and_then(|schema| {
        schema.pointer("/properties/hooks/additionalProperties/properties/event/enum")
    });
    events
        .and_then(|events| Vec::deserialize(events).ok())
        .unwrap_or_default()
}

/// A key that is there counts even when its value is `null`.
fn present<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<Value>, D::Error> {
    Value::deserialize(deserializer).map(Some)
}

/// A list of texts where a `null` entry reads as empty, as the Go app reads it.
pub(crate) fn texts<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Vec<String>>, D::Error> {
    let list: Option<Vec<Option<String>>> = Option::deserialize(deserializer)?;
    Ok(list.map(|list| list.into_iter().map(Option::unwrap_or_default).collect()))
}

/// As [`texts`], for a mapping's values.
pub(crate) fn text_map<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<BTreeMap<String, String>>, D::Error> {
    let map: Option<BTreeMap<String, Option<String>>> = Option::deserialize(deserializer)?;
    let entries = |map: BTreeMap<String, Option<String>>| {
        let entries = map.into_iter();
        entries.map(|(k, v)| (k, v.unwrap_or_default())).collect()
    };
    Ok(map.map(entries))
}

/// `found`'s value of `key`, when it decodes as `T`.
pub(crate) fn decoded<T: DeserializeOwned>(
    found: &BTreeMap<String, String>,
    key: &str,
) -> Option<T> {
    // Through `Value`, where the last of a repeated key wins.
    let value: Value = serde_json::from_str(found.get(key)?).ok()?;
    serde_json::from_value(value).ok()
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Permissions {
    #[serde(deserialize_with = "texts")]
    allow: Option<Vec<String>>,
    #[serde(deserialize_with = "texts")]
    deny: Option<Vec<String>>,
    #[serde(deserialize_with = "present")]
    ask: Option<Value>,
    #[serde(rename = "additionalDirectories", deserialize_with = "present")]
    directories: Option<Value>,
    #[serde(rename = "defaultMode")]
    default_mode: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct StatusLine {
    #[serde(rename = "type")]
    kind: Option<String>,
    command: Option<String>,
    padding: Option<i64>,
    #[serde(rename = "refreshInterval")]
    refresh_interval: Option<i64>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct HookGroup {
    matcher: Option<String>,
    hooks: Option<Vec<Option<Hook>>>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Hook {
    #[serde(rename = "type")]
    kind: Option<String>,
    command: Option<String>,
    timeout: Option<i64>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Server {
    #[serde(rename = "type")]
    kind: Option<String>,
    url: Option<String>,
    #[serde(deserialize_with = "text_map")]
    headers: Option<BTreeMap<String, String>>,
    command: Option<String>,
    #[serde(deserialize_with = "texts")]
    args: Option<Vec<String>>,
    #[serde(deserialize_with = "text_map")]
    env: Option<BTreeMap<String, String>>,
    #[serde(deserialize_with = "present")]
    oauth: Option<Value>,
    #[serde(rename = "headersHelper", deserialize_with = "present")]
    headers_helper: Option<Value>,
}

impl Importer {
    pub(crate) fn claude_settings(&mut self, path: &Path, source: &mut Source) {
        let wanted = ["env", "permissions", "model", "statusLine", "hooks"];
        let Some(top) = read_json(path, MAX_SETTINGS, &wanted, source) else {
            return;
        };
        self.claude_env(&top.found);
        self.claude_permissions(&top.found);
        self.claude_model(&top.found);
        self.claude_status_line(&top.found);
        self.claude_hooks(&top.found);
        for key in &top.others {
            if !LOGIN_KEYS.contains(&key.as_str()) {
                self.skip_key(key, CORE_AGENT_PORT_SKIP_NO_SETTING_BODY.text());
            }
        }
    }

    fn claude_env(&mut self, found: &BTreeMap<String, String>) {
        let env: BTreeMap<String, Value> = decoded(found, "env").unwrap_or_default();
        for (name, value) in env {
            let id = format!("env/{name}");
            let value = match &value {
                Value::String(text) => text,
                Value::Null => "",
                _ => {
                    self.skip(&id, "env", CORE_AGENT_PORT_SKIP_NOT_TEXT_BODY.text());
                    continue;
                }
            };
            if !env_name(&name) {
                self.skip(&id, "env", CORE_AGENT_PORT_SKIP_BAD_NAME_BODY.text());
                continue;
            }
            if name.starts_with("KIRA_") {
                let reason = CoreAgentPortSkipKiraNameBody { prefix: &"KIRA_" };
                self.skip(&id, "env", reason.to_string());
                continue;
            }
            let field = format!("env.{name}");
            let base = format!("env-{name}");
            match self.value(Place::Env(&name), value, &base, &field) {
                Ok(value) => {
                    let op = Op::set(&["env", &name], Node::Text(value.text));
                    self.add(&id, "env", vec![op], value.slots, value.pending);
                }
                Err(reason) => self.skip(&id, "env", reason),
            }
        }
    }

    fn claude_permissions(&mut self, found: &BTreeMap<String, String>) {
        let Some(permissions) = decoded::<Permissions>(found, "permissions") else {
            return;
        };
        for entry in permissions.allow.unwrap_or_default() {
            self.permission("allow", &entry);
        }
        for entry in permissions.deny.unwrap_or_default() {
            self.permission("deny", &entry);
        }
        let no_setting = CORE_AGENT_PORT_SKIP_NO_SETTING_BODY.text();
        if permissions.ask.is_some() {
            self.skip_key("permissions.ask", no_setting);
        }
        if permissions.directories.is_some() {
            self.skip_key("permissions.additionalDirectories", no_setting);
        }
        let mode = permissions.default_mode.unwrap_or_default();
        if mode.is_empty() {
            return;
        }
        let id = "claude/permission_mode";
        if PERMISSION_MODES.contains(&mode.as_str()) {
            let op = Op::set(&[CLAUDE, "permission_mode"], Node::Text(mode));
            self.add(id, "permission_mode", vec![op], Vec::new(), Vec::new());
        } else {
            let reason = CORE_AGENT_PORT_SKIP_BAD_VALUE_BODY.text();
            self.skip(id, "permission_mode", reason);
        }
    }

    /// One allow or deny entry, `kind` naming the list.
    pub(crate) fn permission(&mut self, kind: &str, entry: &str) {
        let id = format!("{kind}/{entry}");
        if entry.is_empty() || entry.len() > MAX_ENTRY {
            self.skip(&id, kind, CORE_AGENT_PORT_SKIP_BAD_VALUE_BODY.text());
            return;
        }
        let op = Op::append(&["permissions", kind], Node::text(entry));
        self.add(&id, kind, vec![op], Vec::new(), Vec::new());
    }

    fn claude_model(&mut self, found: &BTreeMap<String, String>) {
        if !found.contains_key("model") {
            return;
        }
        let id = "claude/model";
        let model: Option<String> = decoded(found, "model");
        let Some(model) = model.filter(|model| matches(&MODEL, model)) else {
            self.skip(id, "model", CORE_AGENT_PORT_SKIP_BAD_VALUE_BODY.text());
            return;
        };
        let op = Op::set(&[CLAUDE, "model"], Node::Text(model));
        self.add(id, "model", vec![op], Vec::new(), Vec::new());
    }

    fn claude_status_line(&mut self, found: &BTreeMap<String, String>) {
        if !found.contains_key("statusLine") {
            return;
        }
        let id = "claude/status_line";
        let line = decoded::<StatusLine>(found, "statusLine").filter(|line| {
            let command = line.command.as_deref().unwrap_or_default();
            line.kind.as_deref() == Some("command")
                && !command.is_empty()
                && command.len() <= MAX_COMMAND
                && line.padding.is_none_or(|n| (0..=10).contains(&n))
                && line
                    .refresh_interval
                    .is_none_or(|n| (1..=3600).contains(&n))
        });
        let Some(line) = line else {
            self.skip(
                id,
                "status_line",
                CORE_AGENT_PORT_SKIP_BAD_VALUE_BODY.text(),
            );
            return;
        };
        let command = Node::Text(line.command.unwrap_or_default());
        let mut entries = vec![("command".to_owned(), command)];
        if let Some(padding) = line.padding {
            entries.push(("padding".to_owned(), Node::Int(padding)));
        }
        if let Some(interval) = line.refresh_interval {
            entries.push(("refresh_interval".to_owned(), Node::Int(interval)));
        }
        let op = Op::set(&[CLAUDE, "status_line"], Node::Map(entries));
        self.add(id, "status_line", vec![op], Vec::new(), Vec::new());
    }

    fn claude_hooks(&mut self, found: &BTreeMap<String, String>) {
        // A `null` group or hook reads as an empty one, as the Go app reads it.
        type ByEvent = BTreeMap<String, Option<Vec<Option<HookGroup>>>>;
        let by_event: ByEvent = decoded(found, "hooks").unwrap_or_default();
        for (event, groups) in by_event {
            for group in groups.unwrap_or_default() {
                let group = group.unwrap_or_default();
                let matcher = group.matcher.unwrap_or_default();
                for hook in group.hooks.unwrap_or_default() {
                    self.claude_hook(&event, &matcher, hook.unwrap_or_default());
                }
            }
        }
    }

    fn claude_hook(&mut self, event: &str, matcher: &str, hook: Hook) {
        let kind = hook.kind.unwrap_or_default();
        if kind != "command" {
            let id = format!("hook-skip/{event}/{kind}");
            let reason = CoreAgentPortSkipHookTypeBody { event: &event };
            self.skip(&id, "hook", reason.to_string());
            return;
        }
        let command = hook.command.unwrap_or_default();
        let timeout = hook.timeout.unwrap_or_default();
        if command.is_empty()
            || command.len() > MAX_COMMAND
            || matcher.len() > MAX_ENTRY
            || !(0..=MAX_TIMEOUT).contains(&timeout)
        {
            let id = format!("hook-skip/{event}/bad");
            self.skip(&id, "hook", CORE_AGENT_PORT_SKIP_BAD_VALUE_BODY.text());
            return;
        }
        let neutral = neutral_event(&EventKind(Cow::Owned(event.to_owned())));
        // A common hook takes a matcher only where every provider matches tools.
        let common =
            neutral.filter(|name| matcher.is_empty() || matches!(*name, "tool_start" | "tool_end"));
        if common.is_none() && !self.hook_events.iter().any(|known| known == event) {
            let id = format!("hook-skip/{event}/event");
            let reason = CoreAgentPortSkipHookEventBody { event: &event };
            self.skip(&id, "hook", reason.to_string());
            return;
        }
        let mut entries = vec![("event".to_owned(), Node::text(common.unwrap_or(event)))];
        if !matcher.is_empty() {
            entries.push(("matcher".to_owned(), Node::text(matcher)));
        }
        entries.push(("command".to_owned(), Node::text(command.clone())));
        if timeout > 0 {
            entries.push(("timeout".to_owned(), Node::Int(timeout)));
        }
        let name = self.hook_name(common.is_none(), event);
        let (id, kind, path) = if common.is_some() {
            (format!("hook/{name}"), "hook", vec!["hooks", &name])
        } else {
            let id = format!("claude.hook/{name}");
            (id, "native_hook", vec![CLAUDE, "hooks", &name])
        };
        let op = Op::set(&path, Node::Map(entries));
        let same = self.same_hook(event, matcher, &command);
        let current = same.then(|| self.current.clone());
        let item = self.add(&id, kind, vec![op], Vec::new(), Vec::new());
        if let Some(current) = current {
            item.same = true;
            item.resolve_state(&current);
        }
    }

    /// The first free `<event>-N`, among the common hooks or Claude's own.
    fn hook_name(&mut self, native: bool, event: &str) -> String {
        let base = sanitize(event);
        let prefix = if native { CLAUDE } else { "" };
        let mut next = 1;
        loop {
            let name = format!("{base}-{next}");
            let taken = if native {
                self.section_hooks().contains_key(&name)
            } else {
                self.settings.hooks.contains_key(&name)
            };
            if !taken && self.hook_names.insert(format!("{prefix}/{name}")) {
                return name;
            }
            next += 1;
        }
    }

    /// The Claude-only hooks of the current settings.
    fn section_hooks(&self) -> BTreeMap<String, Value> {
        let section = self.settings.sections.get(CLAUDE);
        section
            .and_then(|section| section.get("hooks"))
            .and_then(|hooks| BTreeMap::deserialize(hooks).ok())
            .unwrap_or_default()
    }

    fn same_hook(&self, event: &str, matcher: &str, command: &str) -> bool {
        let common = self.settings.hooks.values().any(|hook| {
            let kind = event_kind(&hook.event);
            !kind.0.is_empty()
                && kind.0 == event
                && hook.matcher == matcher
                && hook.command == command
        });
        let is = |hook: &Value, key: &str, want: &str| {
            let text = hook.get(key).and_then(Value::as_str);
            text.unwrap_or_default() == want
        };
        common
            || self.section_hooks().values().any(|hook| {
                is(hook, "event", event)
                    && is(hook, "matcher", matcher)
                    && is(hook, "command", command)
            })
    }

    /// The user servers of Claude's main file; nothing else of it is decoded.
    pub(crate) fn claude_servers(&mut self, path: &Path, source: &mut Source) {
        let Some(top) = read_json(path, MAX_MAIN, &["mcpServers"], source) else {
            return;
        };
        let servers: BTreeMap<String, Value> =
            decoded(&top.found, "mcpServers").unwrap_or_default();
        for (name, server) in servers {
            self.claude_server(&name, server);
        }
    }

    fn claude_server(&mut self, name: &str, value: Value) {
        let id = format!("mcp/{name}");
        let server: Result<Option<Server>, _> = serde_json::from_value(value);
        let Ok(server) = server.map(Option::unwrap_or_default) else {
            self.skip(&id, "mcp", CORE_AGENT_PORT_SKIP_BAD_VALUE_BODY.text());
            return;
        };
        let kind = server.kind.unwrap_or_default();
        let url = server.url.unwrap_or_default();
        let command = server.command.unwrap_or_default();
        let http = kind == "http";
        if kind == "sse" || kind == "ws" {
            let transport = kind.to_uppercase();
            let reason = CoreAgentPortSkipTransportBody {
                transport: &transport,
            };
            self.skip(&id, "mcp", reason.to_string());
        } else if server.oauth.is_some() || server.headers_helper.is_some() {
            self.skip(&id, "mcp", CORE_AGENT_PORT_SKIP_SERVER_AUTH_BODY.text());
        } else if (http && url.is_empty()) || (!http && command.is_empty()) {
            self.skip(&id, "mcp", CORE_AGENT_PORT_SKIP_BAD_VALUE_BODY.text());
        } else if http {
            let native = NativeServer {
                url,
                headers: server.headers.unwrap_or_default(),
                ..NativeServer::default()
            };
            self.server(name, &native);
        } else {
            let native = NativeServer {
                command,
                args: server.args.unwrap_or_default(),
                env: server.env.unwrap_or_default(),
                ..NativeServer::default()
            };
            self.server(name, &native);
        }
    }
}
