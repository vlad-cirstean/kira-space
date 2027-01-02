//! A provider's MCP server as an `mcp_servers` entry.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use kira_messages::messages::catalog::backend::CORE_AGENT_PORT_SKIP_BAD_NAME_BODY;
use kira_messages::text::backend::CoreAgentPortSkipKiraNameBody;
use kira_wire::agentport::SecretSlot;
use regex::Regex;

use crate::classify::Place;
use crate::import::{Importer, matches};
use crate::item::{Node, Op, Pending};

static SERVER_NAME: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^[a-z0-9][a-z0-9_-]{0,63}$").ok());
static ENV_NAME: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^[A-Za-z_][A-Za-z0-9_]*$").ok());

/// Whether `name` can be a variable of the settings.
pub(crate) fn env_name(name: &str) -> bool {
    matches(&ENV_NAME, name)
}

/// A provider's server, its values still native text. It holds literals, so it is never printed.
#[derive(Default)]
pub(crate) struct NativeServer {
    pub(crate) url: String,
    pub(crate) headers: BTreeMap<String, String>,
    pub(crate) command: String,
    pub(crate) args: Vec<String>,
    pub(crate) env: BTreeMap<String, String>,
    pub(crate) disabled: bool,
}

/// The values of one server as they are translated.
struct Fields<'a> {
    importer: &'a mut Importer,
    server: &'a str,
    slots: Vec<SecretSlot>,
    pending: Vec<Pending>,
    /// Why the first value that cannot be expressed is so.
    refused: Option<String>,
}

impl Fields<'_> {
    fn value(&mut self, place: Place<'_>, raw: &str, base: &str, field: &str) -> Node {
        let base = format!("{}-{base}", self.server);
        let field = format!("mcp_servers.{}.{field}", self.server);
        match self.importer.value(place, raw, &base, &field) {
            Ok(value) => {
                self.slots.extend(value.slots);
                self.pending.extend(value.pending);
                Node::Text(value.text)
            }
            Err(reason) => {
                self.refused.get_or_insert(reason);
                Node::Null
            }
        }
    }

    /// A map of `values` under `key`, each placed by its name.
    fn map(
        &mut self,
        key: &str,
        place: fn(&str) -> Place<'_>,
        values: &BTreeMap<String, String>,
    ) -> Node {
        let entries = values.iter().map(|(name, raw)| {
            let field = format!("{key}.{name}");
            let value = self.value(place(name), raw, name, &field);
            (name.clone(), value)
        });
        Node::Map(entries.collect())
    }

    /// The entry's keys, in the order a reader expects them.
    fn entry(&mut self, server: &NativeServer) -> Vec<(String, Node)> {
        let mut entries = Vec::new();
        let mut push = |key: &str, value| entries.push((key.to_owned(), value));
        if server.url.is_empty() {
            let command = self.value(Place::Command, &server.command, "command", "command");
            push("command", command);
            if !server.args.is_empty() {
                let mut previous = "";
                let mut args = Vec::new();
                for (at, raw) in server.args.iter().enumerate() {
                    let base = format!("arg{at}");
                    let field = format!("args.{at}");
                    args.push(self.value(Place::Arg(previous), raw, &base, &field));
                    previous = raw;
                }
                push("args", Node::List(args));
            }
            if !server.env.is_empty() {
                push("env", self.map("env", |name| Place::Env(name), &server.env));
            }
        } else {
            push("url", self.value(Place::Url, &server.url, "url", "url"));
            if !server.headers.is_empty() {
                push(
                    "headers",
                    self.map("headers", |name| Place::Header(name), &server.headers),
                );
            }
        }
        if server.disabled {
            push("enabled", Node::Bool(false));
        }
        entries
    }
}

impl Importer {
    /// Adds the server's item, or a skipped one with the reason.
    pub(crate) fn server(&mut self, name: &str, server: &NativeServer) {
        let id = format!("mcp/{name}");
        let bad_name = CORE_AGENT_PORT_SKIP_BAD_NAME_BODY.text();
        if !matches(&SERVER_NAME, name) {
            self.skip(&id, "mcp", bad_name);
            return;
        }
        if name.starts_with("kira") {
            let reason = CoreAgentPortSkipKiraNameBody { prefix: &"kira" };
            self.skip(&id, "mcp", reason.to_string());
            return;
        }
        let mut keys = server.env.keys();
        if keys.any(|key| !env_name(key) || key.starts_with("KIRA_")) {
            self.skip(&id, "mcp", bad_name);
            return;
        }
        let mut fields = Fields {
            importer: self,
            server: name,
            slots: Vec::new(),
            pending: Vec::new(),
            refused: None,
        };
        let entries = fields.entry(server);
        let Fields {
            slots,
            pending,
            refused,
            ..
        } = fields;
        if let Some(reason) = refused {
            self.skip(&id, "mcp", reason);
            return;
        }
        let op = Op::set(&["mcp_servers", name], Node::Map(entries));
        self.add(&id, "mcp", vec![op], slots, pending);
    }
}
