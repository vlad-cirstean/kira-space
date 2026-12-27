//! What the definition view derives from an object's definition and description.

use kira_wire::model::{ForeignKeyMeta, ObjectDefinition, ObjectMeta};
use serde_json::Value;

use crate::path;

/// The document the Source pane shows and Copy writes.
pub fn text(definition: &ObjectDefinition) -> String {
    if definition.language == "json" {
        return definition.statements.join("\n\n");
    }
    let statements = definition.statements.iter().map(|s| format!("{s};"));
    statements.collect::<Vec<_>>().join("\n\n")
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConstraintRow {
    pub name: String,
    /// The wire constraint type, or `referencedBy`.
    pub kind: String,
    pub detail: String,
    /// The encoded path of the other table of a `foreignKey` or `referencedBy` row.
    pub referenced_path: Option<String>,
}

fn table_of(key: &ForeignKeyMeta) -> String {
    path::tail(&key.referenced_path).map_or_else(|| key.referenced_path.clone(), |(_, name)| name)
}

fn row(kind: &str, key: &ForeignKeyMeta, detail: String) -> ConstraintRow {
    ConstraintRow {
        name: key.name.clone(),
        kind: kind.to_owned(),
        detail,
        referenced_path: Some(key.referenced_path.clone()),
    }
}

/// The constraints of the definition merged with the description's edges, a foreign key once.
pub fn constraint_rows(definition: &ObjectDefinition, meta: &ObjectMeta) -> Vec<ConstraintRow> {
    let mut rows: Vec<ConstraintRow> = definition
        .constraints
        .iter()
        .map(|c| ConstraintRow {
            name: c.name.clone(),
            kind: c.r#type.clone(),
            detail: c.definition.clone(),
            referenced_path: (c.r#type == "foreignKey")
                .then(|| meta.foreign_keys.iter().find(|k| k.name == c.name))
                .flatten()
                .map(|k| k.referenced_path.clone()),
        })
        .collect();
    // Every outbound key should be a named constraint; a mismatch must not drop the edge.
    for key in &meta.foreign_keys {
        if rows.iter().any(|r| r.name == key.name) {
            continue;
        }
        let detail = format!(
            "({}) REFERENCES ({})",
            key.columns.join(", "),
            key.referenced_columns.join(", ")
        );
        rows.push(row("foreignKey", key, detail));
    }
    // Inbound references live on the other table's list, so they are their own rows.
    for key in &meta.referenced_by {
        let detail = format!(
            "{} ({}) -> ({})",
            table_of(key),
            key.referenced_columns.join(", "),
            key.columns.join(", ")
        );
        rows.push(row("referencedBy", key, detail));
    }
    rows
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SchemaField {
    pub name: String,
    pub bson_type: Option<String>,
    pub required: bool,
    pub description: Option<String>,
}

/// The fields of a `$jsonSchema` validator; `None` without a `properties` map, so it shows as text.
pub fn schema_fields(validator: &str) -> Option<Vec<SchemaField>> {
    let parsed: Value = serde_json::from_str(validator).ok()?;
    let properties = parsed.get("properties")?.as_object()?;
    let required = parsed.get("required").and_then(Value::as_array);
    let required: Vec<&str> = required
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let fields = properties.iter().filter_map(|(name, schema)| {
        let schema = schema.as_object()?;
        let kind = schema.get("bsonType").or_else(|| schema.get("type"));
        let bson_type = match kind {
            Some(Value::String(kind)) => Some(kind.clone()),
            Some(Value::Array(kinds)) => {
                let kinds: Vec<&str> = kinds.iter().filter_map(Value::as_str).collect();
                Some(kinds.join(" | "))
            }
            _ => None,
        };
        Some(SchemaField {
            name: name.clone(),
            bson_type,
            required: required.contains(&name.as_str()),
            description: schema
                .get("description")
                .and_then(Value::as_str)
                .map(str::to_owned),
        })
    });
    Some(fields.collect())
}
