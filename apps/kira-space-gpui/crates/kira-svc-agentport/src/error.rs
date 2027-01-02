//! What a call refuses, with the text the user reads. No variant carries a value of a file.

use std::fmt;

use kira_messages::messages::catalog::backend::{
    CORE_AGENT_PORT_EXPIRED_BODY, CORE_AGENT_PORT_STALE_BODY,
};
use kira_messages::text::backend::CoreAgentPortUnknownProviderBody;
use kira_svc_agentcfg::context::ContextError;
use kira_svc_agentcfg::error::SettingsError;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PortError {
    BadRequest(String),
    /// A file changed under the call.
    Conflict(String),
    Failed(String),
}

impl PortError {
    pub fn failed(error: impl fmt::Display) -> Self {
        Self::Failed(error.to_string())
    }

    /// The preview is gone, used or of the other kind.
    pub fn expired() -> Self {
        Self::BadRequest(CORE_AGENT_PORT_EXPIRED_BODY.text().to_owned())
    }

    /// A file changed since the preview.
    pub fn stale() -> Self {
        Self::Conflict(CORE_AGENT_PORT_STALE_BODY.text().to_owned())
    }

    pub fn unknown_provider(provider: &str) -> Self {
        let text = CoreAgentPortUnknownProviderBody {
            provider: &provider,
        };
        Self::BadRequest(text.to_string())
    }
}

impl fmt::Display for PortError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadRequest(why) | Self::Conflict(why) | Self::Failed(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for PortError {}

impl From<SettingsError> for PortError {
    fn from(error: SettingsError) -> Self {
        let why = error.to_string();
        match error {
            SettingsError::Conflict => Self::Conflict(why),
            SettingsError::Launch(_) | SettingsError::Failed(_) => Self::Failed(why),
            _ => Self::BadRequest(why),
        }
    }
}

impl From<ContextError> for PortError {
    fn from(error: ContextError) -> Self {
        let why = error.to_string();
        match error {
            ContextError::Conflict => Self::Conflict(why),
            ContextError::Invalid(_) => Self::BadRequest(why),
            ContextError::Failed(_) => Self::Failed(why),
        }
    }
}
