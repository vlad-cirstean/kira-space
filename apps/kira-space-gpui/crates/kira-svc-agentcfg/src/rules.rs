//! The rules that span fields. Each doc line renders into `AGENTS.md`.

use std::collections::BTreeMap;

use kira_config::{Problem, Rule, child_pointer};
use kira_messages::text::backend::{
    CoreAgentSettingsHookMatcherBody, CoreAgentSettingsKiraEnvBody,
    CoreAgentSettingsKiraServerBody, CoreAgentSettingsServerBothBody,
    CoreAgentSettingsServerFieldBody, CoreAgentSettingsServerNoneBody,
    CoreAgentSettingsSkipHookBody,
};

use crate::model::Settings;

const KIRA_PREFIX: &str = "KIRA_";

pub(crate) fn rules(providers: Vec<String>) -> Vec<Rule<Settings>> {
    vec![
        Rule {
            doc: "An MCP server has `command` or `url`, not both. `args` and `env` go with `command`, `headers` with `url`.",
            check: Box::new(|settings, _| check_transport(settings)),
        },
        Rule {
            doc: "An MCP server name never starts with `kira` (Kira's own servers). An environment variable name never starts with `KIRA_` (Kira's launch variables).",
            check: Box::new(|settings, _| check_kira_names(settings)),
        },
        Rule {
            doc: "`matcher` applies to `tool_start` and `tool_end` hooks only.",
            check: Box::new(|settings, _| check_matchers(settings)),
        },
        Rule {
            doc: "Every `skip_hooks` entry of a provider names a hook in the common `hooks`.",
            check: Box::new(move |settings, _| check_skips(settings, &providers)),
        },
    ]
}

/// A problem at a path; the loader adds its line.
fn problem(path: &[&str], message: impl ToString) -> Problem {
    Problem {
        path: path
            .iter()
            .fold(String::new(), |at, part| child_pointer(&at, part)),
        message: message.to_string(),
        ..Problem::default()
    }
}

fn check_transport(settings: &Settings) -> Option<Problem> {
    for (name, server) in &settings.mcp_servers {
        let field = |field: &str, transport: &str| {
            let text = CoreAgentSettingsServerFieldBody {
                field: &field,
                server: name,
                transport: &transport,
            };
            Some(problem(&["mcp_servers", name, field], text))
        };
        match (server.url.is_empty(), server.command.is_empty()) {
            (false, false) => {
                let text = CoreAgentSettingsServerBothBody { server: name };
                return Some(problem(&["mcp_servers", name, "command"], text));
            }
            (true, true) => {
                let text = CoreAgentSettingsServerNoneBody { server: name };
                return Some(problem(&["mcp_servers", name], text));
            }
            (false, true) if !server.args.is_empty() => return field("args", "command"),
            (false, true) if !server.env.is_empty() => return field("env", "command"),
            (true, false) if !server.headers.is_empty() => return field("headers", "url"),
            _ => {}
        }
    }
    None
}

fn kira_env(env: &BTreeMap<String, String>, at: &[&str]) -> Option<Problem> {
    let name = env.keys().find(|name| name.starts_with(KIRA_PREFIX))?;
    let text = CoreAgentSettingsKiraEnvBody {
        name,
        prefix: &KIRA_PREFIX,
    };
    Some(problem(&[at, &[name.as_str()]].concat(), text))
}

fn check_kira_names(settings: &Settings) -> Option<Problem> {
    for name in settings.mcp_servers.keys() {
        if name.starts_with("kira") {
            let text = CoreAgentSettingsKiraServerBody { server: name };
            return Some(problem(&["mcp_servers", name], text));
        }
    }
    kira_env(&settings.env, &["env"]).or_else(|| {
        settings
            .mcp_servers
            .iter()
            .find_map(|(name, server)| kira_env(&server.env, &["mcp_servers", name, "env"]))
    })
}

fn check_matchers(settings: &Settings) -> Option<Problem> {
    let (name, _) = settings.hooks.iter().find(|(_, hook)| {
        !hook.matcher.is_empty() && !matches!(hook.event.as_str(), "tool_start" | "tool_end")
    })?;
    let text = CoreAgentSettingsHookMatcherBody { hook: name };
    Some(problem(&["hooks", name, "matcher"], text))
}

fn check_skips(settings: &Settings, providers: &[String]) -> Option<Problem> {
    providers.iter().find_map(|id| {
        let skipped = crate::build::skip_hooks(settings.sections.get(id));
        let (at, name) = skipped
            .iter()
            .enumerate()
            .find(|(_, name)| !settings.hooks.contains_key(name.as_str()))?;
        let text = CoreAgentSettingsSkipHookBody { hook: name };
        Some(problem(&[id, "skip_hooks", &at.to_string()], text))
    })
}
