//! The argument schemas of the tools: `schemars` derives the shape, cut to what the tools
//! publish, and each property gets the description of its entry in the agent texts.

use std::sync::Arc;

use kira_agent_texts::{Source, entries, render};
use rmcp::model::JsonObject;
use schemars::JsonSchema;
use schemars::generate::SchemaSettings;
use serde_json::{Value, json};

/// Keywords the derive adds that every turn of every run would pay for.
const DROPPED: [&str; 5] = ["$schema", "title", "format", "default", "description"];

fn generate<T: JsonSchema>(settings: SchemaSettings) -> JsonObject {
    let mut generator = settings
        .with(|s| s.inline_subschemas = true)
        .into_generator();
    let mut schema = generator.root_schema_for::<T>().to_value();
    cut(&mut schema);
    match schema {
        Value::Object(schema) => schema,
        _ => JsonObject::new(),
    }
}

/// Cuts the schema at `value`. Property names are not keywords: only each property's own schema
/// is cut.
fn cut(value: &mut Value) {
    let Value::Object(schema) = value else {
        return;
    };
    for keyword in DROPPED {
        schema.remove(keyword);
    }
    if let Some(Value::Object(properties)) = schema.get_mut("properties") {
        properties.values_mut().for_each(cut);
        schema.insert("additionalProperties".into(), Value::Bool(false));
    }
    if let Some(items) = schema.get_mut("items") {
        cut(items);
    }
}

/// The object schema of the property at `path` (`repos.base` is a property of an item of
/// `repos`).
fn property<'a>(schema: &'a mut JsonObject, path: &str) -> Option<&'a mut JsonObject> {
    let (first, rest) = path.split_once('.').unwrap_or((path, ""));
    let found = schema
        .get_mut("properties")?
        .get_mut(first)?
        .as_object_mut()?;
    if rest.is_empty() {
        return Some(found);
    }
    property(found.get_mut("items")?.as_object_mut()?, rest)
}

/// The input schema of `tool`'s arguments `T`. `vars` holds the variables of the descriptions
/// that take some, by property.
pub(crate) fn input<T: JsonSchema>(
    texts: &dyn Source,
    tool: &str,
    vars: &[(&str, Value)],
) -> JsonObject {
    let shape = generate::<T>(SchemaSettings::draft2020_12());
    describe(shape, texts, tool, vars)
}

/// `schema` with the description of each of `tool`'s arguments.
pub(crate) fn describe(
    mut schema: JsonObject,
    texts: &dyn Source,
    tool: &str,
    vars: &[(&str, Value)],
) -> JsonObject {
    for entry in entries().iter().filter(|entry| entry.parent == tool) {
        let given = vars.iter().find(|(field, _)| *field == entry.field);
        let value = match given {
            Some((_, value)) => value.clone(),
            None => entry.decode(json!({})).unwrap_or_default(),
        };
        if let Some(found) = property(&mut schema, entry.field) {
            found.insert("description".into(), render(texts, entry, &value).into());
        } else {
            tracing::error!(
                scope = "llmprompts",
                id = entry.id,
                "argument without a property"
            );
        }
    }
    schema
}

/// Requires a non-empty string of each property named.
pub(crate) fn non_empty(schema: &mut JsonObject, names: &[&str]) {
    for name in names {
        if let Some(found) = property(schema, name) {
            found.insert("minLength".into(), 1.into());
        }
    }
}

/// Sets keyword `key` of the property `name`.
pub(crate) fn set(schema: &mut JsonObject, name: &str, key: &str, value: Value) {
    if let Some(found) = property(schema, name) {
        found.insert(key.into(), value);
    }
}

pub(crate) fn output<T: JsonSchema>() -> Arc<JsonObject> {
    Arc::new(generate::<T>(
        SchemaSettings::draft2020_12().for_serialize(),
    ))
}
