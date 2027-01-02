use std::borrow::Cow;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct CommentAnchor(pub Cow<'static, str>);

impl CommentAnchor {
    pub const EXACT: Self = Self(Cow::Borrowed("exact"));
    pub const PROJECTED: Self = Self(Cow::Borrowed("projected"));
    pub const REMOVED: Self = Self(Cow::Borrowed("removed"));
    pub const STALE: Self = Self(Cow::Borrowed("stale"));
    pub const UNCOMMITTED: Self = Self(Cow::Borrowed("uncommitted"));
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct LineRange {
    pub start: i64,
    pub end: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Reason(pub Cow<'static, str>);

impl Reason {
    pub const UPSTREAM: Self = Self(Cow::Borrowed("upstream"));
    pub const DEFAULT_BRANCH: Self = Self(Cow::Borrowed("defaultBranch"));
    pub const OVERRIDE: Self = Self(Cow::Borrowed("override"));
    pub const NONE: Self = Self(Cow::Borrowed("none"));
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Candidate {
    pub r#ref: String,
    pub kind: String,
    pub reason: Reason,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct RangeState {
    pub kind: String,
    #[serde(
        rename = "commitCount",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub commit_count: Option<i64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct BaseResolution {
    pub branch: String,
    #[serde(deserialize_with = "crate::required")]
    pub base: Option<String>,
    pub reason: Reason,
    pub range: RangeState,
    #[serde(deserialize_with = "crate::null_default")]
    pub candidates: Vec<Candidate>,
}
