//! The export to OpenCode: its config file with the model, the servers, the permissions and the
//! plugins.

use std::collections::BTreeMap;
use std::path::Path;

use kira_messages::messages::catalog::backend::{
    CORE_AGENT_PORT_EXPORT_OPENCODE_HOOKS_BODY, CORE_AGENT_PORT_EXPORT_PERMISSION_SHAPE_BODY,
};
use kira_messages::text::backend::{
    CoreAgentPortExportOpencodeEnvBody, CoreAgentSettingsOpencodeAllowShadowedBody,
};
use kira_svc_agents::opencode::port::{mcp_doc, merge_permission, permission_doc, refs_from_kira};
use kira_svc_agents::provider::AgentSettings;
use serde::Deserialize;

use crate::claude_export::edit_error;
use crate::error::PortError;
use crate::export::{Dialect, ExportPlan, Exporter};
use crate::files::SETTINGS_MODE;
use crate::jsonc::{Edit, JsonError, without_key};
use crate::port::Port;
use crate::read::{MAX_SETTINGS, top_level};
use crate::targets::{OPENCODE, ROLE_CONFIG, Targets};

const DIALECT: Dialect = Dialect {
    refs: refs_from_kira,
    agent: "OpenCode",
};

#[derive(Default, Deserialize)]
#[serde(default)]
struct Section {
    model: String,
    plugins: Vec<String>,
}

/// The file without the `$schema` that OpenCode adds on every run.
fn without_schema(data: &[u8]) -> Vec<u8> {
    match std::str::from_utf8(data) {
        Ok(text) => without_key(text, "$schema").into_bytes(),
        Err(_) => data.to_vec(),
    }
}

/// The entries of the `permission` mapping as text, in their own rule order; `None` when it is no
/// mapping.
fn permission_entries(text: &str) -> Option<BTreeMap<String, String>> {
    let Some(raw) = top_level(text, &["permission"])
        .ok()?
        .found
        .remove("permission")
    else {
        return Some(BTreeMap::new());
    };
    if raw.trim() == "null" {
        return Some(BTreeMap::new());
    }
    let keys = top_level(&raw, &[]).ok()?.others;
    let keys: Vec<&str> = keys.iter().map(String::as_str).collect();
    Some(top_level(&raw, &keys).ok()?.found)
}

fn mcp(
    edit: &mut Edit,
    path: &Path,
    settings: &AgentSettings,
    exporter: &mut Exporter,
) -> Result<(), PortError> {
    for server in &settings.mcp {
        let Some(converted) = exporter.server(server, DIALECT) else {
            continue;
        };
        let document = mcp_doc(std::slice::from_ref(&converted));
        let Some(entry) = document.get(server.name.as_str()) else {
            continue;
        };
        let entry = serde_json::to_string(entry).map_err(PortError::failed)?;
        edit.set(&["mcp", &server.name], &entry)
            .map_err(|error| edit_error(path, error))?;
    }
    Ok(())
}

fn permissions(
    edit: &mut Edit,
    path: &Path,
    before: &str,
    settings: &AgentSettings,
    exporter: &mut Exporter,
) -> Result<(), PortError> {
    let (document, notes) = permission_doc(&settings.allow, &settings.deny)
        .map_err(|error| PortError::BadRequest(error.to_string()))?;
    exporter.notes.extend(notes);
    if document.is_empty() {
        return Ok(());
    }
    let shape = CORE_AGENT_PORT_EXPORT_PERMISSION_SHAPE_BODY.text();
    let current = if before.trim().is_empty() {
        Some(BTreeMap::new())
    } else {
        permission_entries(before)
    };
    let Some(current) = current else {
        exporter.skip("permission", shape);
        return Ok(());
    };
    for (key, rules) in &document {
        let merged = match current.get(key) {
            None => rules.clone(),
            Some(old) => {
                let Ok((merged, shadowed)) = merge_permission(old, rules) else {
                    exporter.skip(&format!("permission.{key}"), shape);
                    continue;
                };
                for pattern in shadowed {
                    let entry = format!("{key}.{pattern}");
                    let note = CoreAgentSettingsOpencodeAllowShadowedBody { entry: &entry };
                    exporter.notes.push(note.to_string());
                }
                merged
            }
        };
        edit.set(&["permission", key], &merged)
            .map_err(|error| edit_error(path, error))?;
    }
    Ok(())
}

impl Port {
    pub(crate) fn export_opencode(
        &self,
        targets: &Targets,
        exporter: &mut Exporter,
        plan: &mut ExportPlan,
    ) -> Result<(), PortError> {
        let settings = self.typed_settings(OPENCODE)?;
        let section: Section = if settings.section.is_empty() {
            Section::default()
        } else {
            serde_json::from_str(&settings.section).map_err(PortError::failed)?
        };
        let Some(path) = targets.path(ROLE_CONFIG) else {
            return Ok(());
        };
        let mut file = self.planned(ROLE_CONFIG, path, SETTINGS_MODE, MAX_SETTINGS)?;
        file.compared = without_schema;
        let failed = |error| edit_error(&file.path, error);
        let before = std::str::from_utf8(&file.before).map_err(|_| failed(JsonError::NotJson))?;
        let mut edit = Edit::new(before).map_err(failed)?;
        if !section.model.is_empty() {
            let model = serde_json::to_string(&section.model).map_err(PortError::failed)?;
            edit.set(&["model"], &model).map_err(failed)?;
        }
        mcp(&mut edit, &file.path, &settings, exporter)?;
        permissions(&mut edit, &file.path, before, &settings, exporter)?;
        for plugin in &section.plugins {
            let plugin = serde_json::to_string(plugin).map_err(PortError::failed)?;
            edit.append(&["plugin"], &plugin).map_err(failed)?;
        }
        if !settings.env.is_empty() {
            let names: Vec<&str> = settings.env.keys().map(String::as_str).collect();
            let names = names.join(", ");
            let note = CoreAgentPortExportOpencodeEnvBody { names: &names };
            exporter.notes.push(note.to_string());
        }
        if !settings.hooks.is_empty() {
            let note = CORE_AGENT_PORT_EXPORT_OPENCODE_HOOKS_BODY.text();
            exporter.notes.push(note.to_owned());
        }
        file.after = edit.finish().map_err(failed)?.into_bytes();
        plan.files.push(file);
        Ok(())
    }
}
