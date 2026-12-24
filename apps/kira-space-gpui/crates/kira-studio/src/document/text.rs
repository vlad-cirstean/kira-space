use serde_json::{Map, Value};

use super::{Kind, Node, date_millis, finite, is_code, number, only, only_str, parse, str_in};
use crate::beautify::{self, Mode};
use crate::celleditor::iso_utc;

fn shell_node(node: &Node, depth: usize, out: &mut String) {
    let (open, close) = match node.kind {
        Kind::Scalar => return out.push_str(&node.text),
        Kind::Array => ('[', ']'),
        Kind::Object => ('{', '}'),
    };
    out.push(open);
    for (i, child) in node.children.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push('\n');
        out.push_str(&"  ".repeat(depth + 1));
        if node.kind == Kind::Object {
            out.push_str(&Value::from(child.key.as_str()).to_string());
            out.push_str(": ");
        }
        shell_node(child, depth + 1, out);
    }
    if !node.children.is_empty() {
        out.push('\n');
        out.push_str(&"  ".repeat(depth));
    }
    out.push(close);
}

/// The editable text of a document: an indented shell literal, constructor calls where the engine
/// reads them back, else canonical EJSON as it stands. A body that does not parse stays raw.
pub fn shell_text(body: &str) -> String {
    let Some(root) = parse(body) else {
        return body.to_owned();
    };
    let mut out = String::new();
    shell_node(&root, 0, &mut out);
    out
}

fn rewritten(body: &str, rewrite: fn(&Value) -> Value) -> String {
    serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|parsed| serde_json::to_string_pretty(&rewrite(&parsed)).ok())
        .unwrap_or_else(|| body.to_owned())
}

fn mapped(
    map: &Map<String, Value>,
    key: impl Fn(&str) -> &str,
    value: fn(&Value) -> Value,
) -> Value {
    let members = map.iter().map(|(k, v)| (key(k).to_owned(), value(v)));
    Value::Object(members.collect())
}

/// Numbers and dates the relaxed way.
fn relaxed(value: &Value) -> Value {
    let map = match value {
        Value::Array(items) => return Value::Array(items.iter().map(relaxed).collect()),
        Value::Object(map) => map,
        other => return other.clone(),
    };
    if let Some(n) = only_str(map, "$numberInt").and_then(finite) {
        return number(n);
    }
    // Past 2^53 an Int64 keeps its wrapper rather than rounding.
    if let Some(n) = only_str(map, "$numberLong").and_then(|s| s.trim().parse::<i64>().ok())
        && n.unsigned_abs() < 1 << 53
    {
        return Value::from(n);
    }
    if let Some(raw) = only_str(map, "$numberDouble") {
        return finite(raw).map_or_else(|| value.clone(), number);
    }
    if let Some(ms) = only(map, "$date").and_then(date_millis)
        && ms >= 0
    {
        return serde_json::json!({ "$date": iso_utc(ms) });
    }
    mapped(map, |k| k, relaxed)
}

/// Plain JSON: no `$` annotation anywhere.
fn plain(value: &Value) -> Value {
    let map = match value {
        Value::Array(items) => return Value::Array(items.iter().map(plain).collect()),
        Value::Object(map) => map,
        other => return other.clone(),
    };
    if let Some(id) = only_str(map, "$oid") {
        return Value::from(id);
    }
    if let Some(ms) = only(map, "$date").and_then(date_millis) {
        return Value::from(iso_utc(ms));
    }
    let numeric = ["$numberInt", "$numberLong", "$numberDecimal"];
    if let Some(n) = numeric.iter().find_map(|key| only_str(map, key)) {
        return finite(n).map_or(Value::Null, number);
    }
    if let Some(raw) = only_str(map, "$numberDouble") {
        return finite(raw).map_or_else(|| Value::from(raw), number);
    }
    if let Some(pattern) = only(map, "$regularExpression").and_then(|v| str_in(v, "pattern")) {
        return Value::from(pattern);
    }
    if is_code(map) {
        return map.get("$code").cloned().unwrap_or_default();
    }
    mapped(map, |k| k.strip_prefix('$').unwrap_or(k), plain)
}

/// The document as Relaxed Extended JSON; the raw body when it does not parse.
pub fn relaxed_text(body: &str) -> String {
    rewritten(body, relaxed)
}

/// The document as plain JSON; the raw body when it does not parse.
pub fn plain_json(body: &str) -> String {
    rewritten(body, plain)
}

/// How every document of a page copies at once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CopyAll {
    Plain,
    Shell,
    Canonical,
    Relaxed,
}

/// `[`, each item comma joined and indented, `]`.
fn json_array(items: impl Iterator<Item = String>) -> String {
    let items: Vec<String> = items
        .map(|item| format!("  {}", item.replace('\n', "\n  ")))
        .collect();
    format!("[\n{}\n]", items.join(",\n"))
}

/// Shell copies one compact literal a line, what pasting several into mongosh takes.
pub fn copy_all(format: CopyAll, bodies: &[&str]) -> String {
    let each = bodies.iter().copied();
    match format {
        CopyAll::Plain => json_array(each.map(plain_json)),
        CopyAll::Relaxed => json_array(each.map(relaxed_text)),
        CopyAll::Canonical => json_array(each.map(beautify::pretty_json)),
        CopyAll::Shell => each
            .map(|body| {
                let indented = shell_text(body);
                beautify::shell(&indented, Mode::Compact).unwrap_or(indented)
            })
            .collect::<Vec<_>>()
            .join("\n"),
    }
}
