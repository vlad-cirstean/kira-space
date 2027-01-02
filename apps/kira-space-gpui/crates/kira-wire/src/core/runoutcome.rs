use std::borrow::Cow;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Status(pub Cow<'static, str>);

impl Status {
    pub const DONE: Self = Self(Cow::Borrowed("done"));
    pub const FAILED: Self = Self(Cow::Borrowed("failed"));
    pub const BLOCKED: Self = Self(Cow::Borrowed("blocked"));
    pub const CANCELLED: Self = Self(Cow::Borrowed("cancelled"));
    pub const SKIPPED: Self = Self(Cow::Borrowed("skipped"));
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Source(pub Cow<'static, str>);

impl Source {
    pub const AGENT: Self = Self(Cow::Borrowed("agent"));
    pub const EXIT: Self = Self(Cow::Borrowed("exit"));
    pub const TIMEOUT: Self = Self(Cow::Borrowed("timeout"));
    pub const START: Self = Self(Cow::Borrowed("start"));
    pub const USER: Self = Self(Cow::Borrowed("user"));
    pub const RESTART: Self = Self(Cow::Borrowed("restart"));
    pub const VERIFY: Self = Self(Cow::Borrowed("verify"));
    pub const BUDGET: Self = Self(Cow::Borrowed("budget"));
    pub const SCHEDULE: Self = Self(Cow::Borrowed("schedule"));
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Outcome {
    pub status: Status,
    pub reason: String,
    pub source: Source,
    pub reported: bool,
    #[serde(rename = "exitCode", default, skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<i64>,
    #[serde(
        rename = "lastError",
        default,
        skip_serializing_if = "String::is_empty"
    )]
    pub last_error: String,
    #[serde(
        rename = "outputTail",
        default,
        skip_serializing_if = "String::is_empty"
    )]
    pub output_tail: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub summary: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub result: String,
    #[serde(rename = "costUsd", default, skip_serializing_if = "Option::is_none")]
    pub cost_usd: Option<f64>,
    #[serde(
        rename = "permissionDenials",
        default,
        deserialize_with = "crate::null_default",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub permission_denials: Vec<String>,
}
