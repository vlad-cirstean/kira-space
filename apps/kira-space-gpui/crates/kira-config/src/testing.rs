//! The probe schema shared by this crate's tests.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{Rule, Schema};

pub(crate) const SCHEMA: &[u8] = include_bytes!("../testdata/probe.schema.json");

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Probe {
    pub(crate) name: String,
    pub(crate) retries: i64,
    pub(crate) mode: String,
    pub(crate) target: Target,
    pub(crate) tags: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Target {
    pub(crate) url: String,
    pub(crate) headers: BTreeMap<String, String>,
}

pub(crate) fn probe(rules: Vec<Rule<Probe>>) -> Schema<Probe> {
    Schema::new(SCHEMA, rules).expect("probe schema")
}
