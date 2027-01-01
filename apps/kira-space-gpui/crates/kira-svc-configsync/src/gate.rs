//! The credential gate on what comes in and what a user copies out. A message names the place,
//! never the value.

use kira_base::credshape;
use kira_config::{Doc, Kind, Node};
use kira_messages::text::backend::SpaceConfigSyncGateLiteralCredentialBody;
use serde_json::Value;

use crate::words;

/// Keys that hold a credential wherever they appear: a literal is blocked, a reference passes.
const SECRET_KEYS: [&str; 10] = [
    "password",
    "passwd",
    "pwd",
    "secret",
    "token",
    "api_key",
    "apikey",
    "access_token",
    "client_secret",
    "private_key",
];

fn holds_secret_name(parent: &str, key: &str) -> bool {
    if parent == "env" || parent == "headers" {
        return credshape::name(key);
    }
    SECRET_KEYS.contains(&key.to_lowercase().replace('-', "_").as_str())
}

fn literal(text: &str) -> bool {
    !text.is_empty() && !text.contains("${")
}

fn credential_shaped(text: &str) -> bool {
    credshape::value(text) || words::uri_password(text)
}

fn at(line: usize, path: &[String]) -> String {
    match (path.is_empty(), line) {
        (true, _) => format!("line {line}"),
        (false, 0) => format!("/{}", path.join("/")),
        (false, _) => format!("/{} (line {line})", path.join("/")),
    }
}

fn message(line: usize, path: &[String]) -> String {
    SpaceConfigSyncGateLiteralCredentialBody {
        at: &at(line, path),
    }
    .to_string()
}

fn literal_node(node: &Node) -> bool {
    node.kind() == Kind::Scalar && node.tag() == "!!str" && literal(node.value())
}

fn scan_node(node: &Node, parent: &str, path: &[String]) -> Option<(usize, Vec<String>)> {
    let below = |name: String| [path, &[name]].concat();
    match node.kind() {
        Kind::Mapping => node.entries().find_map(|(key, value)| {
            let child = below(key.value().to_owned());
            if literal_node(value) && holds_secret_name(parent, key.value()) {
                return Some((value.line(), child));
            }
            scan_node(value, key.value(), &child)
        }),
        Kind::Sequence => node
            .children()
            .iter()
            .enumerate()
            .find_map(|(i, item)| scan_node(item, "", &below(i.to_string()))),
        Kind::Scalar if literal_node(node) && credential_shaped(node.value()) => {
            Some((node.line(), path.to_vec()))
        }
        Kind::Scalar | Kind::Alias => None,
    }
}

/// The first literal credential in shared YAML or JSON, or in the words of a markdown file.
/// References pass; text that does not parse is another check's to name.
pub fn credential_problem(text: &str, markdown: bool) -> Option<String> {
    if markdown {
        return markdown_credential(text);
    }
    let doc = Doc::parse(text).ok()?;
    let (line, path) = scan_node(doc.root()?, "", &[])?;
    Some(message(line, &path))
}

/// Pure hex passes: commit ids are common.
fn markdown_credential(text: &str) -> Option<String> {
    text.split('\n').enumerate().find_map(|(i, line)| {
        line.split_whitespace()
            .map(|word| word.trim_matches(|c| "`\"'()[]{}<>,;:.*".contains(c)))
            .any(|word| {
                !word.is_empty()
                    && !word.contains("${")
                    && !words::is_hex(word)
                    && credshape::value(word)
            })
            .then(|| message(i + 1, &[]))
    })
}

fn scan_value(value: &Value, parent: &str, path: &[String]) -> Option<Vec<String>> {
    let below = |name: &str| [path, &[name.to_owned()]].concat();
    match value {
        Value::Object(map) => {
            let mut entries: Vec<_> = map.iter().collect();
            entries.sort_by(|a, b| a.0.cmp(b.0));
            entries.into_iter().find_map(|(key, value)| {
                let child = below(key);
                if value.as_str().is_some_and(literal) && holds_secret_name(parent, key) {
                    return Some(child);
                }
                scan_value(value, key, &child)
            })
        }
        Value::Array(items) => items
            .iter()
            .enumerate()
            .find_map(|(i, item)| scan_value(item, "", &below(&i.to_string()))),
        Value::String(text) => (literal(text) && credential_shaped(text)).then(|| path.to_vec()),
        _ => None,
    }
}

/// [`credential_problem`] for one entry's value; the entry id carries the key name.
pub fn entry_credential_problem(id: &str, value: &Value) -> Option<String> {
    let (parent, name) = id.split_once('/').unwrap_or((id, ""));
    if (parent == "env" || parent == "headers")
        && value.as_str().is_some_and(literal)
        && credshape::name(name)
    {
        return Some(message(0, &[parent.to_owned(), name.to_owned()]));
    }
    scan_value(value, "", &[id.to_owned()]).map(|path| message(0, &path))
}

/// A credential embedded in a string value, which [`credential_problem`] does not see.
pub fn script_credential_problem(text: &str) -> Option<String> {
    let doc = Doc::parse(text).ok()?;
    let (line, path) = words::scan(doc.root()?, &[])?;
    Some(message(line, &path))
}

/// Where the first literal credential of a rendered shared repos file is, by both scans of the
/// import side.
pub fn shared_credential_at(text: &str) -> Option<String> {
    let doc = Doc::parse(text).ok()?;
    let root = doc.root()?;
    let (line, path) = scan_node(root, "", &[]).or_else(|| words::scan(root, &[]))?;
    Some(at(line, &path))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn gate_rules() {
        let files = [
            ("password: hunter2\n", true),
            ("password: ${secret:db}\n", false),
            ("auth:\n  token: abc\n", true),
            ("uri: postgres://u:p@h/db\n", true),
            ("uri: postgres://u@h/db\n", false),
            ("uri: postgres://u:${secret:p}@h/db\n", false),
            ("env:\n  GITHUB_TOKEN: hunter2\n", true),
            ("env:\n  MODE: dev\n", false),
            ("bearer_token_env_var: MY_TOKEN\n", false),
            ("password: 12\n", false),
        ];
        for (text, blocked) in files {
            assert_eq!(credential_problem(text, false).is_some(), blocked, "{text}");
        }
        let entries = [
            ("env/GITHUB_TOKEN", json!("hunter2"), true),
            ("env/GITHUB_TOKEN", json!("${secret:gh}"), false),
            ("env/MODE", json!("dev"), false),
            ("mcp_servers/s", json!({"env": {"API_KEY": "x"}}), true),
            ("mcp_servers/s", json!({"password": "x"}), true),
        ];
        for (id, value, blocked) in entries {
            assert_eq!(
                entry_credential_problem(id, &value).is_some(),
                blocked,
                "{id}"
            );
        }
    }
}
