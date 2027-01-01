//! `kira-config.yaml`, the manifest of a shared repository.

use kira_config::read_yaml;
use kira_messages::messages::catalog::backend as catalog;
use kira_messages::text::backend::SpaceConfigSyncManifestModuleBody;
use kira_wire::configsync::Problem;
use serde_json::Value;

use crate::modules::SYNC_MODULES;

pub const KIND: &str = "manifest";
const VERSION: i64 = 1;

pub fn problem(message: &str) -> Problem {
    Problem {
        kind: KIND.to_owned(),
        message: message.to_owned(),
    }
}

/// An integer, or a whole number written as a float, as Go's reader takes one.
fn integer(value: &Value) -> Option<i64> {
    match value {
        Value::Null => Some(0),
        Value::Number(number) => number.as_i64().or_else(|| {
            let float = number.as_f64()?;
            #[expect(
                clippy::cast_possible_truncation,
                reason = "checked to be whole and small"
            )]
            (float.fract() == 0.0 && float.abs() < 1e15).then_some(float as i64)
        }),
        _ => None,
    }
}

/// Any scalar as its text, as Go's reader fills a string.
fn text(value: &Value) -> Option<String> {
    match value {
        Value::Null => Some(String::new()),
        Value::String(text) => Some(text.clone()),
        Value::Bool(_) | Value::Number(_) => Some(value.to_string()),
        Value::Array(_) | Value::Object(_) => None,
    }
}

/// The module names the manifest lists.
pub fn parse(source: &[u8]) -> Result<Vec<String>, Problem> {
    let invalid = || problem(catalog::SPACE_CONFIG_SYNC_MANIFEST_INVALID_BODY.text());
    let Value::Object(map) = read_yaml(source).map_err(|_| invalid())?.value else {
        return Err(invalid());
    };
    if map.keys().any(|key| key != "version" && key != "modules") {
        return Err(invalid());
    }
    let version = map
        .get("version")
        .map_or(Some(0), integer)
        .ok_or_else(invalid)?;
    let modules = match map.get("modules") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(items)) => items
            .iter()
            .map(text)
            .collect::<Option<Vec<_>>>()
            .ok_or_else(invalid)?,
        Some(_) => return Err(invalid()),
    };
    if version != VERSION {
        return Err(problem(
            catalog::SPACE_CONFIG_SYNC_MANIFEST_VERSION_BODY.text(),
        ));
    }
    if let Some(unknown) = modules
        .iter()
        .find(|name| !SYNC_MODULES.contains(&name.as_str()))
    {
        let message = SpaceConfigSyncManifestModuleBody { name: unknown };
        return Err(problem(&message.to_string()));
    }
    Ok(modules)
}
