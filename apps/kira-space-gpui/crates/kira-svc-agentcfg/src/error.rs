//! What a settings call refuses, with the text the user reads. No variant carries a secret value.

use std::fmt;

use kira_messages::messages::catalog::backend::{
    CORE_AGENT_SETTINGS_CHANGED_BODY, CORE_AGENT_SETTINGS_NO_STORE_BODY,
    CORE_AGENT_SETTINGS_SECRET_NAME_BODY, CORE_AGENT_SETTINGS_SECRET_VALUE_BODY,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SettingsError {
    /// The file changed since it was loaded.
    Conflict,
    /// The text cannot be saved.
    Invalid(String),
    SecretName,
    SecretValue,
    /// This program has no secret store.
    NoStore,
    /// A ticked server is not in the source any more.
    ServerGone {
        name: String,
        agent: String,
    },
    /// A launch that cannot get its settings.
    Launch(String),
    Failed(String),
}

impl SettingsError {
    pub(crate) fn launch(why: impl fmt::Display) -> Self {
        Self::Launch(format!("agent settings: {why}"))
    }

    pub(crate) fn failed(why: impl fmt::Display) -> Self {
        Self::Failed(why.to_string())
    }
}

impl fmt::Display for SettingsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Conflict => f.write_str(CORE_AGENT_SETTINGS_CHANGED_BODY.text()),
            Self::SecretName => f.write_str(CORE_AGENT_SETTINGS_SECRET_NAME_BODY.text()),
            Self::SecretValue => f.write_str(CORE_AGENT_SETTINGS_SECRET_VALUE_BODY.text()),
            Self::NoStore => f.write_str(CORE_AGENT_SETTINGS_NO_STORE_BODY.text()),
            Self::ServerGone { name, agent } => {
                write!(f, "MCP server {name} is no longer in your {agent} config")
            }
            Self::Invalid(why) | Self::Launch(why) | Self::Failed(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for SettingsError {}
