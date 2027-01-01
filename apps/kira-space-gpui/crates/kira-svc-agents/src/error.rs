//! A provider's failure, with the text the user reads.

use std::fmt;

use kira_messages::messages::catalog::backend::CORE_AGENT_PROVIDER_GONE_BODY;
use kira_messages::text::backend::{CoreAgentMissingBody, CoreAgentMissingRoleBody};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorKind {
    NotFound,
    Unsupported,
    /// The provider a stored conversation ran under is not registered any more.
    Gone,
    /// The caller left and the child of a run goes on without this process.
    Detached,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentError {
    pub kind: ErrorKind,
    pub message: String,
}

impl AgentError {
    pub fn new(kind: ErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }

    pub fn failed(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Failed, message)
    }

    /// The refusal for a role the provider does not have.
    pub fn missing_role(agent: &str, role: &str) -> Self {
        let text = CoreAgentMissingRoleBody {
            agent: &agent,
            role: &role,
        };
        Self::new(ErrorKind::Unsupported, text.to_string())
    }

    /// The CLI is at none of the places in `probed`.
    pub fn cli_missing(product: &str, probed: &[String]) -> Self {
        let text = CoreAgentMissingBody {
            product: &product,
            probed: &probed.join(", "),
        };
        Self::new(ErrorKind::NotFound, text.to_string())
    }

    pub fn provider_gone() -> Self {
        Self::new(ErrorKind::Gone, CORE_AGENT_PROVIDER_GONE_BODY.text())
    }
}

impl fmt::Display for AgentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for AgentError {}
