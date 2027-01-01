//! The CLI's config documents from the app's settings and from a run.

use std::collections::BTreeMap;

use kira_messages::messages::catalog::backend::{
    CORE_AGENT_SETTINGS_KIRA_ADDS_HOOKS_BODY, CORE_AGENT_SETTINGS_KIRA_ADDS_MCP_BODY,
    CORE_AGENT_SETTINGS_OPENCODE_TOO_LARGE_BODY,
};
use kira_messages::text::backend::{
    CoreAgentSettingsOpencodeAllowNotAppliedBody, CoreAgentSettingsOpencodeEnvCarriedBody,
    CoreAgentSettingsOpencodeFileCarriedBody, CoreAgentSettingsOpencodeHookNotAppliedBody,
    CoreAgentSettingsOpencodeRefSyntaxBody,
};
use serde::{Deserialize, Serialize};

use crate::error::AgentError;
use crate::opencode::facts::{MAX_CONFIG_CONTENT, SUBSTITUTION_MARKS};
use crate::opencode::rules::{Rules, merge_rules, translate_rules};
use crate::opencode::servers;
use crate::provider::{AgentSettings, AppConfig, NativeConfig, NativeFile};

/// The `opencode` section of `settings.yaml`.
pub(super) const SCHEMA: &str = include_str!("settings.schema.json");

pub(super) const CONFIG_ROLE: &str = "config";
pub(super) const MCP_ROLE: &str = "mcp";

#[derive(Default, Deserialize)]
#[serde(default)]
struct Section {
    model: Option<String>,
    plugins: Option<Vec<String>>,
}

/// An inline config document. The app's part holds no credential, since `mcp` servers go to a file
/// of their own; a run's `mcp` only switches the user's servers off. Fields are in key order.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Doc {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub instructions: Vec<String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub mcp: BTreeMap<String, Switch>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub model: String,
    #[serde(skip_serializing_if = "Rules::is_empty")]
    pub permission: Rules,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub plugin: Vec<String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub tools: BTreeMap<String, bool>,
}

#[derive(Default, Serialize, Deserialize)]
pub(super) struct Switch {
    pub enabled: bool,
}

impl Doc {
    /// The app's inline document of `app`, empty without one.
    pub(super) fn of_app(app: &AppConfig) -> Result<Self, AgentError> {
        match app.inline.get(CONFIG_ROLE).filter(|raw| !raw.is_empty()) {
            Some(raw) => serde_json::from_slice(raw)
                .map_err(|error| AgentError::failed(format!("opencode: app settings: {error}"))),
            None => Ok(Self::default()),
        }
    }

    pub(super) fn encode(&self) -> Result<String, AgentError> {
        serde_json::to_string(self)
            .map_err(|error| AgentError::failed(format!("opencode: encode settings: {error}")))
    }

    /// Merges the app's document into a run's: model and plugin are set, and the run's own tool
    /// rules go last, so they win over the owner's.
    pub(super) fn merge_app(&mut self, app: &AppConfig) -> Result<(), AgentError> {
        let owner = Self::of_app(app)?;
        if !owner.model.is_empty() {
            self.model = owner.model;
        }
        if !owner.plugin.is_empty() {
            self.plugin = owner.plugin;
        }
        for (key, rules) in owner.permission {
            let merged = match self.permission.remove(&key) {
                Some(mine) => mine.under(rules),
                None => rules,
            };
            self.permission.insert(key, merged);
        }
        Ok(())
    }
}

/// Refuses a document the CLI would expand a reference in.
pub(super) fn check_marks(data: &str) -> Result<(), AgentError> {
    if SUBSTITUTION_MARKS.iter().any(|mark| data.contains(mark)) {
        let text = CoreAgentSettingsOpencodeRefSyntaxBody {
            marks: &SUBSTITUTION_MARKS.join(" or "),
        };
        return Err(AgentError::failed(text.to_string()));
    }
    Ok(())
}

/// The rules of the user's lists, and a note per allow entry the CLI cannot express. Deny goes
/// last, since the last matching rule wins.
pub(super) fn permissions(
    allow: &[String],
    deny: &[String],
) -> Result<(Rules, Vec<String>), AgentError> {
    let mut rules = Rules::new();
    let mut notes = Vec::new();
    for entry in allow {
        match translate_rules(std::slice::from_ref(entry), "allow") {
            Ok(more) => merge_rules(&mut rules, more),
            Err(_) => {
                notes.push(CoreAgentSettingsOpencodeAllowNotAppliedBody { entry }.to_string());
            }
        }
    }
    merge_rules(&mut rules, translate_rules(deny, "deny")?);
    Ok((rules, notes))
}

/// Every launch kind gets the same documents. An allow rule OpenCode cannot express is noted; a
/// deny rule it cannot express refuses the launch.
pub(super) fn render(settings: &AgentSettings) -> Result<NativeConfig, AgentError> {
    let section: Section = if settings.section.is_empty() {
        Section::default()
    } else {
        serde_json::from_str(&settings.section)
            .map_err(|error| AgentError::failed(format!("opencode: settings section: {error}")))?
    };
    let mut out = NativeConfig::default();
    let mut doc = Doc {
        model: section.model.unwrap_or_default(),
        plugin: section.plugins.unwrap_or_default(),
        ..Doc::default()
    };
    (doc.permission, out.notes) = permissions(&settings.allow, &settings.deny)?;
    for hook in &settings.hooks {
        let text = CoreAgentSettingsOpencodeHookNotAppliedBody { hook: &hook.name };
        out.notes.push(text.to_string());
    }
    if !doc.model.is_empty() || !doc.permission.is_empty() || !doc.plugin.is_empty() {
        let data = doc.encode()?;
        check_marks(&data)?;
        if data.len() > MAX_CONFIG_CONTENT {
            let text = CORE_AGENT_SETTINGS_OPENCODE_TOO_LARGE_BODY.text();
            return Err(AgentError::failed(text));
        }
        out.files.push(NativeFile {
            role: CONFIG_ROLE.to_owned(),
            name: "opencode config".to_owned(),
            data: data.into_bytes(),
            inline: true,
        });
        let text = CoreAgentSettingsOpencodeEnvCarriedBody {
            name: &"OPENCODE_CONFIG_CONTENT",
        };
        out.notes.push(text.to_string());
    }
    if !settings.mcp.is_empty() {
        out.files.push(NativeFile {
            role: MCP_ROLE.to_owned(),
            name: "opencode mcp.json".to_owned(),
            data: servers::mcp_config(&settings.mcp)?,
            inline: false,
        });
        let text = CoreAgentSettingsOpencodeFileCarriedBody {
            name: &"OPENCODE_CONFIG",
        };
        out.notes.push(text.to_string());
    }
    out.env = settings
        .env
        .iter()
        .map(|(name, value)| (name.clone(), value.clone()))
        .collect();
    Ok(out)
}

/// What Kira adds beside the user's settings, for the settings view.
pub(super) fn kira_adds() -> Vec<String> {
    [
        CORE_AGENT_SETTINGS_KIRA_ADDS_HOOKS_BODY,
        CORE_AGENT_SETTINGS_KIRA_ADDS_MCP_BODY,
    ]
    .map(|message| message.text().to_owned())
    .to_vec()
}
