use std::borrow::Cow;

use serde::{Deserialize, Serialize};

use crate::Json;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct VarView {
    pub name: String,
    pub required: bool,
    pub example: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Kind(pub Cow<'static, str>);

impl Kind {
    pub const SYSTEM: Self = Self(Cow::Borrowed("system"));
    pub const MESSAGE: Self = Self(Cow::Borrowed("message"));
    pub const SUFFIX: Self = Self(Cow::Borrowed("suffix"));
    pub const INSTRUCTIONS: Self = Self(Cow::Borrowed("instructions"));
    pub const TOOL: Self = Self(Cow::Borrowed("tool"));
    pub const ARGUMENT: Self = Self(Cow::Borrowed("argument"));
    pub const TOOL_RESULT: Self = Self(Cow::Borrowed("toolResult"));
    pub const FRAGMENT: Self = Self(Cow::Borrowed("fragment"));
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Applies(pub Cow<'static, str>);

impl Applies {
    pub const NEXT_CALL: Self = Self(Cow::Borrowed("nextCall"));
    pub const NEW_SESSION: Self = Self(Cow::Borrowed("newSession"));
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct PromptView {
    pub id: String,
    pub kind: Kind,
    pub parent: String,
    pub field: String,
    pub name: String,
    #[serde(rename = "titleKey")]
    pub title_key: String,
    #[serde(rename = "purposeKey")]
    pub purpose_key: String,
    #[serde(rename = "usedByKey")]
    pub used_by_key: String,
    pub applies: Applies,
    #[serde(deserialize_with = "crate::null_default")]
    pub vars: Vec<VarView>,
    #[serde(deserialize_with = "crate::null_default")]
    pub fragments: Vec<String>,
    pub schema: String,
    #[serde(rename = "defaultText")]
    pub default_text: String,
    pub text: String,
    pub hash: String,
    pub overridden: bool,
    pub invalid: String,
    #[serde(rename = "defaultChanged")]
    pub default_changed: bool,
    #[serde(rename = "updatedAt")]
    pub updated_at: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct PromptList {
    #[serde(deserialize_with = "crate::null_default")]
    pub prompts: Vec<PromptView>,
    #[serde(rename = "storeError")]
    pub store_error: String,
    pub revision: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct Change {
    pub id: String,
    pub text: String,
    #[serde(rename = "baseHash")]
    pub base_hash: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct SaveArgs {
    #[serde(deserialize_with = "crate::null_default")]
    pub changes: Vec<Change>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct PreviewArgs {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(skip_serializing_if = "serde_json::Value::is_null")]
    pub vars: Json,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Problem {
    pub id: String,
    pub message: String,
    pub line: i64,
    pub col: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Part {
    pub text: String,
    pub var: String,
    pub value: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct PromptPreview {
    #[serde(deserialize_with = "crate::null_default")]
    pub errors: Vec<Problem>,
    #[serde(deserialize_with = "crate::null_default")]
    pub parts: Vec<Part>,
}
