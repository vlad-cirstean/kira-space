//! The socket protocol: one JSON line each way.

use std::ffi::OsStr;

use serde::{Deserialize, Serialize};

pub(crate) const SOCKET: &str = "KIRA_ASKPASS_SOCK";
pub(crate) const TOKEN: &str = "KIRA_ASKPASS_TOKEN";
pub(crate) const OP_ID: &str = "KIRA_ASKPASS_OPID";
pub(crate) const TIMEOUT_MS: &str = "KIRA_ASKPASS_TIMEOUT_MS";

pub(crate) fn var(
    name: &str,
    value: impl AsRef<OsStr>,
) -> (std::ffi::OsString, std::ffi::OsString) {
    (name.into(), value.as_ref().to_owned())
}

#[derive(Serialize, Deserialize)]
pub(crate) struct Ask {
    pub token: String,
    #[serde(rename = "opId")]
    pub op_id: String,
    pub prompt: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub confirm: bool,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct Reply<'a> {
    pub ok: bool,
    #[serde(borrow, default, skip_serializing_if = "str::is_empty")]
    pub answer: std::borrow::Cow<'a, str>,
}
