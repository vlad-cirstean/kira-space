//! MCP wiring of the CLI: its document, and the list of the user's own servers.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use kira_process::run::Env;
use kira_process::text::sanitize_line;
use kira_wire::harness::UserServer;
use regex::Regex;
use serde_json::{Value, json};
use url::Url;

use crate::error::AgentError;
use crate::mcp::{ListCommand, McpServer, program_name, status_word, url_host};
use crate::opencode::{env, facts, settings};

static SERVER: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^[•*]\s+\S\s+([A-Za-z0-9_.-]+)\s+(\S.*)$").ok());
static DETAIL: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"^\|\s+(\S.*)$").ok());

/// The entries of the `mcp` key, by server name.
pub fn mcp_doc(servers: &[McpServer]) -> BTreeMap<&str, BTreeMap<&'static str, Value>> {
    let mut by_name = BTreeMap::new();
    for server in servers {
        let mut entry: BTreeMap<&str, Value> = BTreeMap::new();
        entry.insert("enabled", json!(true));
        if server.url.is_empty() {
            let command: Vec<&String> = std::iter::once(&server.command)
                .chain(&server.args)
                .collect();
            entry.insert("type", json!("local"));
            entry.insert("command", json!(command));
            if !server.env.is_empty() {
                entry.insert("environment", json!(server.env));
            }
        } else {
            entry.insert("type", json!("remote"));
            entry.insert("url", json!(server.url));
            if !server.headers.is_empty() {
                entry.insert("headers", json!(server.headers));
            }
        }
        by_name.insert(server.name.as_str(), entry);
    }
    by_name
}

/// The `mcp` document. A value the CLI would expand is refused.
pub(super) fn mcp_config(servers: &[McpServer]) -> Result<Vec<u8>, AgentError> {
    let data = serde_json::to_string(&BTreeMap::from([("mcp", mcp_doc(servers))]))
        .map_err(|error| AgentError::failed(format!("opencode: encode mcp config: {error}")))?;
    settings::check_marks(&data)?;
    Ok(data.into_bytes())
}

/// `opencode mcp list` from the folder in question.
pub(super) struct ListServers;

impl ListCommand for ListServers {
    fn label(&self) -> &'static str {
        facts::LABEL
    }

    fn script(&self) -> &'static str {
        "exec opencode mcp list"
    }

    fn env(&self, environ: Env) -> Env {
        env::scrub(environ)
    }

    fn parse(&self, out: &str) -> Option<Vec<UserServer>> {
        parse(out)
    }
}

/// A server line, then an indented line with its URL or command.
fn parse(out: &str) -> Option<Vec<UserServer>> {
    let (Some(server), Some(detail)) = (SERVER.as_ref(), DETAIL.as_ref()) else {
        return None;
    };
    let lines: Vec<String> = out
        .split('\n')
        .map(|line| sanitize_line(line.as_bytes()))
        .collect();
    let out = lines.join("\n");
    let mut servers: Vec<UserServer> = Vec::new();
    let mut open = false;
    for line in out.split('\n') {
        let line = line.trim_end_matches(' ');
        if let Some(found) = server.captures(line) {
            servers.push(UserServer {
                name: found[1].to_owned(),
                transport: "stdio".to_owned(),
                target: String::new(),
                status: status_word(&found[2]).to_owned(),
            });
            open = true;
        } else if open
            && let Some(found) = detail.captures(line)
            && let Some(last) = servers.last_mut()
        {
            let (transport, target) = target_of(found[1].trim());
            last.transport = transport.to_owned();
            last.target = target;
        }
    }
    let known = !servers.is_empty()
        || out.contains("server(s)")
        || out.to_lowercase().contains("no mcp servers");
    known.then_some(servers)
}

/// A URL gives the host, anything else the program's name.
fn target_of(text: &str) -> (&'static str, String) {
    let web = Url::parse(text)
        .is_ok_and(|url| matches!(url.scheme(), "http" | "https") && url.host().is_some());
    if web {
        ("http", url_host(text))
    } else {
        ("stdio", program_name(text))
    }
}
