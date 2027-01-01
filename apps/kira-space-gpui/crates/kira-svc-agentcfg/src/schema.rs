//! The schema of `settings.yaml`: the common keys, and one section from each provider that takes
//! settings.

use kira_config::Schema;
use kira_svc_agents::registry::Registry;
use serde_json::Value;

use crate::error::SettingsError;
use crate::model::Settings;
use crate::rules::rules;

const BASE: &str = include_str!("settings.schema.json");

/// The schema and the ids that have a section, in registration order.
pub(crate) fn assemble(
    providers: &Registry,
) -> Result<(Schema<Settings>, Vec<String>), SettingsError> {
    let bad = |what: &str, why: &dyn std::fmt::Display| {
        SettingsError::Failed(format!("agentcfg: {what}schema: {why}"))
    };
    let mut root: Value = serde_json::from_str(BASE).map_err(|error| bad("", &error))?;
    let mut ids = Vec::new();
    for id in providers.ids() {
        let Some(provider) = providers.get(id) else {
            continue;
        };
        let Some(host) = provider.settings_host() else {
            continue;
        };
        let what = format!("{id} settings ");
        let mut section: Value =
            serde_json::from_str(host.settings_schema()).map_err(|error| bad(&what, &error))?;
        if let Some(section) = section.as_object_mut() {
            section.remove("$schema");
        }
        match root.get_mut("properties").and_then(Value::as_object_mut) {
            Some(properties) => properties.insert(id.to_owned(), section),
            None => return Err(bad("", &"no properties")),
        };
        ids.push(id.to_owned());
    }
    let text = root.to_string();
    let schema =
        Schema::new(text.as_bytes(), rules(ids.clone())).map_err(|error| bad("", &error))?;
    Ok((schema, ids))
}
