//! The chosen items' edits of `settings.yaml`. Comments and layout outside them stay.

use kira_config::{Doc, EditError, same_value};
use serde_json::Value;

use crate::item::{Op, lookup};

/// The top-level key order of a fresh file; any other key follows, by name.
const ORDER: [&str; 4] = ["env", "permissions", "mcp_servers", "hooks"];

fn rank(op: &Op) -> (usize, &str) {
    let key = op.path.first().map_or("", String::as_str);
    let rank = ORDER.iter().position(|known| *known == key);
    (rank.unwrap_or(ORDER.len()), key)
}

/// `text` with `ops` in it. `settings` is what `text` holds, for the entries a list already has.
pub fn edit(text: &str, settings: &Value, ops: &[&Op]) -> Result<String, EditError> {
    let mut doc = Doc::parse(text).map_err(EditError::Syntax)?;
    let mut ops = ops.to_vec();
    if doc.root().is_none() {
        // Stable, so the entries of one key keep the chosen order.
        ops.sort_by(|a, b| rank(a).cmp(&rank(b)));
    }
    let mut appended: Vec<(&[String], Value)> = Vec::new();
    for op in ops {
        if !op.append {
            doc.set_in_order(&op.path, &op.value)?;
            continue;
        }
        let value = op.value.json();
        let listed = lookup(settings, &op.path)
            .and_then(Value::as_array)
            .is_some_and(|list| list.iter().any(|entry| same_value(entry, &value)));
        let done = appended
            .iter()
            .any(|(path, done)| *path == op.path && same_value(done, &value));
        if !listed && !done {
            doc.append(&op.path, &value)?;
            appended.push((&op.path, value));
        }
    }
    Ok(doc.into_text())
}
