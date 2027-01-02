use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ModelOption {
    pub id: String,
    pub label: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Info {
    pub id: String,
    pub label: String,
    #[serde(rename = "productLabel")]
    pub product_label: String,
    pub command: String,
    #[serde(rename = "headlessLabel")]
    pub headless_label: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub models: Vec<ModelOption>,
    #[serde(rename = "defaultModel")]
    pub default_model: String,
    pub hooks: bool,
    pub usage: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Entry {
    pub id: String,
    pub label: String,
    #[serde(rename = "productLabel")]
    pub product_label: String,
    pub command: String,
    #[serde(rename = "headlessLabel")]
    pub headless_label: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub models: Vec<ModelOption>,
    #[serde(rename = "defaultModel")]
    pub default_model: String,
    pub hooks: bool,
    pub usage: bool,
    pub available: bool,
}
