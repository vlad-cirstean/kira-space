//! The secrets the settings name. Values go from the store to a launch and are never shown.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use futures_util::future::BoxFuture;
use kira_config::{RefKind, refs};
use kira_wire::Secret;
use kira_wire::agentcfg::SecretView;
use kira_wire::secrets::Status;
use serde_json::Value;

use crate::model::Settings;

/// The resolver namespace of agent settings, never written in a file.
pub(crate) const NAMESPACE: &str = "agent";

/// The most of one saved credential.
const MAX_SECRET: usize = 64 << 10;

/// The agent credentials of the app. The calls block, but for [`SecretStore::open_for_launch`].
/// An error text never holds a value.
pub trait SecretStore: Send + Sync {
    fn status(&self) -> Status;
    /// The saved names, never their values.
    fn names(&self) -> Result<Vec<String>, SecretStoreError>;
    /// Every saved value, opened at once.
    fn open(&self) -> Result<Opened, SecretStoreError>;
    /// [`SecretStore::open`] for a launch, which runs where no call may block.
    fn open_for_launch(&self) -> BoxFuture<'_, Result<Opened, SecretStoreError>> {
        Box::pin(async { self.open() })
    }
    fn put(&self, name: &str, value: &Secret) -> Result<(), SecretStoreError>;
    /// An absent name is no error.
    fn delete(&self, name: &str) -> Result<(), SecretStoreError>;
}

#[derive(Clone, Debug, Default)]
pub struct Opened {
    pub values: BTreeMap<String, Secret>,
    /// The names whose saved value cannot be read, with why.
    pub unreadable: BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SecretStoreError(pub String);

impl fmt::Display for SecretStoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for SecretStoreError {}

/// A name a `${secret:name}` reference can carry.
pub(crate) fn valid_name(name: &str) -> bool {
    matches!(
        refs(&format!("${{secret:{name}}}")).as_deref(),
        Ok([only]) if only.kind == RefKind::Secret && only.name == name
    )
}

pub(crate) fn valid_value(value: &str) -> bool {
    !value.is_empty() && value.len() <= MAX_SECRET && !value.contains('\0')
}

/// Every string of the settings.
pub(crate) fn strings(settings: &Settings) -> Vec<String> {
    fn walk(value: &Value, out: &mut Vec<String>) {
        match value {
            Value::String(text) => out.push(text.clone()),
            Value::Array(items) => items.iter().for_each(|item| walk(item, out)),
            Value::Object(map) => map.values().for_each(|item| walk(item, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    if let Ok(value) = serde_json::to_value(settings) {
        walk(&value, &mut out);
    }
    out
}

/// The names of the references of one kind in `texts`.
pub(crate) fn referenced<'a>(
    texts: impl IntoIterator<Item = &'a str>,
    kind: RefKind,
) -> BTreeSet<String> {
    texts
        .into_iter()
        .filter_map(|text| refs(text).ok())
        .flatten()
        .filter(|reference| reference.kind == kind)
        .map(|reference| reference.name)
        .collect()
}

/// The saved and the referenced names by name.
pub(crate) fn views(saved: &[String], referenced: &BTreeSet<String>) -> Vec<SecretView> {
    let mut names: BTreeSet<&String> = saved.iter().collect();
    names.extend(referenced);
    names
        .into_iter()
        .map(|name| SecretView {
            set: saved.contains(name),
            referenced: referenced.contains(name),
            name: name.clone(),
        })
        .collect()
}
