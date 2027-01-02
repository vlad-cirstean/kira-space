use serde::{Deserialize, Serialize};
use std::borrow::Cow;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ClaimArgs {
    pub id: String,
    #[serde(rename = "windowKey")]
    pub window_key: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Kind(pub Cow<'static, str>);

impl Kind {
    pub const SCHEDULE: Self = Self(Cow::Borrowed("schedule"));
    pub const GIT_CREDENTIAL: Self = Self(Cow::Borrowed("git-credential"));
    pub const HANDOVER: Self = Self(Cow::Borrowed("handover"));
    pub const MOBILE_PAIRING: Self = Self(Cow::Borrowed("mobile-pairing"));
    pub const UPDATE: Self = Self(Cow::Borrowed("update"));
    pub const QUIT: Self = Self(Cow::Borrowed("quit"));
    pub const STOP_WORK: Self = Self(Cow::Borrowed("stop-work"));
    pub const MASKING: Self = Self(Cow::Borrowed("masking"));
    pub const MCP_HELD: Self = Self(Cow::Borrowed("mcp-held"));
    pub const APPROVAL: Self = Self(Cow::Borrowed("approval"));
    pub const PREPARED: Self = Self(Cow::Borrowed("prepared"));
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct RaiseArgs {
    pub kind: Kind,
    pub r#ref: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Routed {
    pub id: String,
    pub kind: Kind,
    pub r#ref: String,
    pub origin: String,
    pub title: String,
    #[serde(rename = "createdAt")]
    pub created_at: i64,
    pub target: String,
}
