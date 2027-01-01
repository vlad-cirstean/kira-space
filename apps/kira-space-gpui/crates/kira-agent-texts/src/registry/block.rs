//! The texts the Go data program's agent server sends. One copy for both sides: Go embeds the same
//! file.

use std::collections::BTreeMap;

use kira_wire::llmprompts::Kind;
use serde::Deserialize;
use serde_json::Value as Json;

use super::records::{ExecVars, LimitVars, NoVars};
use super::{Entry, STUDIO, build};
use crate::vars::Vars;

const FILE: &str = include_str!("../../../../../../internal/llmprompts/block.json");

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Row {
    id: String,
    kind: Kind,
    #[serde(default)]
    parent: String,
    #[serde(default)]
    field: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    title_key: String,
    #[serde(default)]
    purpose_key: String,
    #[serde(default)]
    used_by_key: String,
    default: String,
    example: BTreeMap<String, Json>,
}

/// A file that does not read gives no entry; the registry test then fails on the missing ids.
pub(super) fn entries(to: &mut Vec<Entry>) {
    let rows: Vec<Row> = serde_json::from_str(FILE).unwrap_or_else(|error| {
        tracing::error!(scope = "llmprompts", %error, "block texts do not read");
        Vec::new()
    });
    to.extend(rows.into_iter().filter_map(|row| {
        // The variables type is told by the example's keys.
        if row.example.contains_key("grammar") {
            entry::<ExecVars>(row)
        } else if row.example.is_empty() {
            entry::<NoVars>(row)
        } else {
            entry::<LimitVars>(row)
        }
    }));
}

fn leak(text: String) -> &'static str {
    Box::leak(text.into_boxed_str())
}

fn entry<V: Vars + Clone + Send + Sync>(row: Row) -> Option<Entry> {
    let example = Json::Object(row.example.into_iter().collect());
    let example: V = match super::deserialize(example) {
        Ok(example) => example,
        Err(error) => {
            tracing::error!(scope = "llmprompts", id = row.id, %error, "bad block example");
            return None;
        }
    };
    let mut entry = build(
        leak(row.id),
        row.kind,
        STUDIO,
        leak(row.default),
        move || example.clone(),
    );
    entry.parent = leak(row.parent);
    entry.field = leak(row.field);
    entry.name = leak(row.name);
    entry.title_key = row.title_key;
    entry.purpose_key = row.purpose_key;
    entry.used_by_key = row.used_by_key;
    Some(entry)
}
