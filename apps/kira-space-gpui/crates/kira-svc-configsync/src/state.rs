//! `state.json`: what the last sync left.

use std::path::Path;
use std::sync::Mutex;

use kira_base::json::{go_text, indent};
use kira_files::{Service, WriteOptions};
use kira_wire::configsync::Problem;
use serde::Deserialize;
use serde_json::Value;

use crate::settings::sync_dir;

pub const FILE: &str = "state.json";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    pub fetched: String,
    pub applied: String,
    pub fetched_at: String,
    pub applied_at: String,
    pub problem: Option<Problem>,
    pub dismissed: String,
    /// The modules the fetched commit's manifest names.
    pub manifest: Vec<String>,
}

/// A missing and a `null` field read alike, as in Go.
#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Raw {
    fetched: Option<String>,
    applied: Option<String>,
    fetched_at: Option<String>,
    applied_at: Option<String>,
    problem: Option<Problem>,
    dismissed: Option<String>,
    manifest: Option<Vec<String>>,
}

static LOCK: Mutex<()> = Mutex::new(());

pub(crate) fn quoted(text: &str) -> String {
    go_text(&Value::String(text.to_owned()))
}

/// A compact object with its fields in the order given, as Go writes a struct.
pub(crate) fn object(fields: &[(&str, String)]) -> String {
    let fields: Vec<_> = fields
        .iter()
        .map(|(name, value)| format!("{}:{value}", quoted(name)))
        .collect();
    format!("{{{}}}", fields.join(","))
}

pub(crate) fn array(items: impl IntoIterator<Item = String>) -> String {
    format!("[{}]", items.into_iter().collect::<Vec<_>>().join(","))
}

/// Compact text as the two-space form Go's `json.MarshalIndent` writes.
pub(crate) fn indented(compact: &str) -> Result<String, String> {
    indent(compact).ok_or_else(|| "configsync: text is not JSON".to_owned())
}

/// The file's text.
pub fn encode(state: &State) -> Result<String, String> {
    let mut fields = vec![
        ("fetched", quoted(&state.fetched)),
        ("applied", quoted(&state.applied)),
        ("fetchedAt", quoted(&state.fetched_at)),
        ("appliedAt", quoted(&state.applied_at)),
    ];
    if let Some(problem) = &state.problem {
        let text = object(&[
            ("kind", quoted(&problem.kind)),
            ("message", quoted(&problem.message)),
        ]);
        fields.push(("problem", text));
    }
    fields.push(("dismissed", quoted(&state.dismissed)));
    if !state.manifest.is_empty() {
        fields.push(("manifest", array(state.manifest.iter().map(|m| quoted(m)))));
    }
    indented(&object(&fields))
}

/// An unreadable state is an empty one.
pub fn decode(bytes: &[u8]) -> State {
    let raw: Raw = serde_json::from_slice(bytes).unwrap_or_default();
    State {
        fetched: raw.fetched.unwrap_or_default(),
        applied: raw.applied.unwrap_or_default(),
        fetched_at: raw.fetched_at.unwrap_or_default(),
        applied_at: raw.applied_at.unwrap_or_default(),
        problem: raw.problem,
        dismissed: raw.dismissed.unwrap_or_default(),
        manifest: raw.manifest.unwrap_or_default(),
    }
}

pub fn load(home: &Path) -> State {
    Service::host()
        .read(&sync_dir(home).join(FILE), 0)
        .map_or_else(|_| State::default(), |(bytes, _)| decode(&bytes))
}

pub fn save(home: &Path, state: &State) -> Result<(), String> {
    let _held = kira_base::sync::lock(&LOCK);
    let text = encode(state)?;
    Service::host()
        .write(
            &sync_dir(home).join(FILE),
            text.as_bytes(),
            &WriteOptions::default(),
        )
        .map(drop)
        .map_err(|error| error.to_string())
}
