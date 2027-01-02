use std::borrow::Cow;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct EventKind(pub Cow<'static, str>);

impl EventKind {
    pub const SESSION_START: Self = Self(Cow::Borrowed("SessionStart"));
    pub const SESSION_END: Self = Self(Cow::Borrowed("SessionEnd"));
    pub const USER_PROMPT_SUBMIT: Self = Self(Cow::Borrowed("UserPromptSubmit"));
    pub const PRE_TOOL_USE: Self = Self(Cow::Borrowed("PreToolUse"));
    pub const POST_TOOL_USE: Self = Self(Cow::Borrowed("PostToolUse"));
    pub const NOTIFICATION: Self = Self(Cow::Borrowed("Notification"));
    pub const STOP: Self = Self(Cow::Borrowed("Stop"));
    pub const SUBAGENT_STOP: Self = Self(Cow::Borrowed("SubagentStop"));
    pub const PERMISSION_REQUEST: Self = Self(Cow::Borrowed("PermissionRequest"));
    pub const KIRA_USAGE: Self = Self(Cow::Borrowed("KiraUsage"));
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct AgentEvent {
    #[serde(rename = "terminalId")]
    pub terminal_id: String,
    pub event: EventKind,
    #[serde(rename = "sessionId")]
    pub session_id: String,
    pub cwd: String,
    #[serde(rename = "toolName")]
    pub tool_name: String,
    #[serde(rename = "toolUseId")]
    pub tool_use_id: String,
    #[serde(rename = "notificationType")]
    pub notification_type: String,
    pub message: String,
    pub source: String,
    pub reason: String,
    #[serde(rename = "lastAssistantMessage")]
    pub last_assistant_message: String,
    #[serde(rename = "agentId")]
    pub agent_id: String,
    pub background: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct UserServer {
    pub name: String,
    pub transport: String,
    pub target: String,
    pub status: String,
}
