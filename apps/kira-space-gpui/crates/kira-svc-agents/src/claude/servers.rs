//! MCP wiring of the CLI: its documents, and the list of the user's own servers.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::LazyLock;

use kira_process::run::Env;
use kira_wire::harness::UserServer;
use regex::Regex;
use serde_json::{Value, json};
use url::{Position, Url};

use crate::claude::{env, facts};
use crate::error::AgentError;
use crate::mcp::{ListCommand, McpServer, status_word};

/// One server line of `claude mcp list`: name, target, a status mark and the status.
static LINE: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^([A-Za-z0-9_-]+): (.*?) - [^\t\n\f\r \p{L}\p{N}]+ (.*)$").ok());

/// The `--mcp-config` document.
pub(super) fn mcp_config(servers: &[McpServer]) -> Result<Vec<u8>, AgentError> {
    let mut by_name: BTreeMap<&str, BTreeMap<&str, Value>> = BTreeMap::new();
    for server in servers {
        let mut entry: BTreeMap<&str, Value> = BTreeMap::new();
        if server.url.is_empty() {
            // The CLI refuses a null `args` or `env`, so each is left out when empty.
            entry.insert("command", json!(server.command));
            if !server.args.is_empty() {
                entry.insert("args", json!(server.args));
            }
            if !server.env.is_empty() {
                entry.insert("env", json!(server.env));
            }
        } else {
            entry.insert("type", json!("http"));
            entry.insert("url", json!(server.url));
            entry.insert("headers", json!(server.headers));
        }
        // The CLI ignores values under 1000 ms.
        if let Some(timeout) = server.timeout.filter(|timeout| !timeout.is_zero()) {
            entry.insert("timeout", json!(timeout.as_millis()));
        }
        by_name.insert(&server.name, entry);
    }
    serde_json::to_vec(&BTreeMap::from([("mcpServers", by_name)]))
        .map_err(|error| AgentError::failed(format!("claude: encode mcp config: {error}")))
}

/// `claude mcp list` from the folder in question.
pub(super) struct ListServers;

impl ListCommand for ListServers {
    fn label(&self) -> &'static str {
        facts::LABEL
    }

    fn script(&self) -> &'static str {
        "exec claude mcp list"
    }

    fn env(&self, environ: Env) -> Env {
        env::scrub(environ)
    }

    fn parse(&self, out: &str) -> Option<Vec<UserServer>> {
        Some(parse(out))
    }
}

/// Only name, transport, host or command name and a status word are kept: never arguments, paths,
/// query strings or the rest of a line.
fn parse(out: &str) -> Vec<UserServer> {
    let Some(pattern) = LINE.as_ref() else {
        return Vec::new();
    };
    out.split('\n')
        .filter_map(|line| pattern.captures(line.trim_end_matches('\r')))
        .map(|found| {
            let target = found[2].trim();
            let (transport, target) = match (
                target.strip_suffix(" (HTTP)"),
                target.strip_suffix(" (SSE)"),
            ) {
                (Some(url), _) => ("http", host(url)),
                (_, Some(url)) => ("sse", host(url)),
                _ => ("stdio", program(target)),
            };
            UserServer {
                name: found[1].to_owned(),
                transport: transport.to_owned(),
                target,
                status: status_word(&found[3]).to_owned(),
            }
        })
        .collect()
}

/// Host and port of `url`, without user info.
fn host(url: &str) -> String {
    Url::parse(url.trim())
        .map(|url| url[Position::BeforeHost..Position::AfterPort].to_owned())
        .unwrap_or_default()
}

fn program(command: &str) -> String {
    let first = command.split(' ').next().unwrap_or_default();
    Path::new(first).file_name().map_or_else(
        || first.to_owned(),
        |name| name.to_string_lossy().into_owned(),
    )
}
