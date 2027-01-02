//! One provider's input from the settings.

use std::collections::BTreeMap;

use kira_svc_agents::mcp::McpServer;
use kira_svc_agents::provider::{AgentSettings, UserHook};
use kira_wire::harness::EventKind;
use serde_json::Value;

use crate::error::SettingsError;
use crate::model::{ServerDef, Settings};

/// The seconds of a hook that names none.
const HOOK_TIMEOUT: i64 = 60;

/// A reference-resolving text function; its error never holds a secret value.
pub(crate) type Resolve<'a> = &'a dyn Fn(&str) -> Result<String, String>;

/// The neutral hook names, as the schema lists them.
const HOOK_EVENTS: [(&str, EventKind); 7] = [
    ("session_start", EventKind::SESSION_START),
    ("session_end", EventKind::SESSION_END),
    ("prompt", EventKind::USER_PROMPT_SUBMIT),
    ("tool_start", EventKind::PRE_TOOL_USE),
    ("tool_end", EventKind::POST_TOOL_USE),
    ("notification", EventKind::NOTIFICATION),
    ("turn_end", EventKind::STOP),
];

/// The event of a neutral hook name; the empty kind for any other text.
pub fn event_kind(neutral: &str) -> EventKind {
    HOOK_EVENTS
        .iter()
        .find(|(name, _)| *name == neutral)
        .map_or_else(EventKind::default, |(_, kind)| kind.clone())
}

/// The neutral hook name of an event, `None` for one a user hook cannot name.
pub fn neutral_event(kind: &EventKind) -> Option<&'static str> {
    HOOK_EVENTS
        .iter()
        .find(|(_, event)| event == kind)
        .map(|(name, _)| *name)
}

/// The `skip_hooks` of a provider section.
pub(crate) fn skip_hooks(section: Option<&Value>) -> Vec<String> {
    section
        .and_then(|section| section.get("skip_hooks"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|name| name.as_str().map(str::to_owned))
        .collect()
}

/// The section as compact JSON with its keys sorted, in every build of `serde_json`.
fn section_text(section: Option<&Value>) -> String {
    section.map_or_else(String::new, |section| {
        let mut sorted = section.clone();
        sorted.sort_all_objects();
        sorted.to_string()
    })
}

fn resolve_map(
    map: &BTreeMap<String, String>,
    resolve: Resolve<'_>,
) -> Result<BTreeMap<String, String>, String> {
    map.iter()
        .map(|(name, text)| {
            let value = resolve(text).map_err(|error| format!("{name}: {error}"))?;
            Ok((name.clone(), value))
        })
        .collect()
}

fn server(name: &str, def: &ServerDef, resolve: Resolve<'_>) -> Result<McpServer, String> {
    let at =
        |field: &'static str| move |error: String| format!("mcp_servers.{name}.{field}: {error}");
    Ok(McpServer {
        name: name.to_owned(),
        url: resolve(&def.url).map_err(at("url"))?,
        command: resolve(&def.command).map_err(at("command"))?,
        headers: resolve_map(&def.headers, resolve).map_err(at("headers"))?,
        env: resolve_map(&def.env, resolve).map_err(at("env"))?,
        args: def
            .args
            .iter()
            .map(|arg| resolve(arg).map_err(at("args")))
            .collect::<Result<_, _>>()?,
        timeout: None,
    })
}

impl Settings {
    /// [`Self::agent_settings`] with every reference left as written.
    pub(crate) fn as_typed(&self, provider: &str) -> Result<AgentSettings, SettingsError> {
        self.agent_settings(provider, &|text| Ok(text.to_owned()))
            .map_err(SettingsError::Failed)
    }

    /// `provider`'s input with env and server fields resolved; disabled servers and skipped hooks
    /// drop out. `hermetic` is the caller's to set.
    pub(crate) fn agent_settings(
        &self,
        provider: &str,
        resolve: Resolve<'_>,
    ) -> Result<AgentSettings, String> {
        let section = self.sections.get(provider);
        let skipped = skip_hooks(section);
        let enabled = self.mcp_servers.iter().filter(|(_, def)| def.is_enabled());
        Ok(AgentSettings {
            env: resolve_map(&self.env, resolve)?,
            mcp: enabled
                .map(|(name, def)| server(name, def, resolve))
                .collect::<Result<_, _>>()?,
            allow: self.permissions.allow.clone(),
            deny: self.permissions.deny.clone(),
            hooks: self
                .hooks
                .iter()
                .filter(|(name, _)| !skipped.contains(name))
                .map(|(name, hook)| UserHook {
                    name: name.clone(),
                    matcher: hook.matcher.clone(),
                    command: hook.command.clone(),
                    event: event_kind(&hook.event),
                    timeout_sec: match hook.timeout {
                        0 => HOOK_TIMEOUT,
                        seconds => seconds,
                    },
                })
                .collect(),
            section: section_text(section),
            hermetic: false,
        })
    }
}
