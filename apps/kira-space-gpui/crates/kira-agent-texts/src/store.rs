//! One app's overrides file, read again whenever its time or size changes so another process's
//! edit reaches the next call.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::SystemTime;

use kira_base::clock::{Clock as _, SystemClock};
use kira_files::{FileError, Kind, Service, WriteOptions};
use kira_messages::messages::catalog::backend as messages;
use kira_wire::llmprompts::{Change, Problem};
use serde::{Deserialize, Serialize};

use crate::check::{unknown, validate_changes, validate_text};
use crate::prompt::{Resolved, Source, default_text};
use crate::registry::{entries, entry};

pub const FOLDER: &str = "prompts";
pub const FILE: &str = "llm-prompts.json";
pub(crate) const VERSION: u64 = 1;
const MAX_FILE_BYTES: u64 = 8 << 20;

/// Identifies a text, for conflicts and for a changed default.
pub fn hash(text: &str) -> String {
    // `text_hash` gives nothing for no text, which is not the hash of one.
    const EMPTY: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
    if text.is_empty() {
        return EMPTY.to_owned();
    }
    kira_config::text_hash(text.as_bytes())
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(crate) struct Stored {
    pub(crate) text: String,
    pub(crate) default_hash: String,
    pub(crate) updated_at: i64,
}

#[derive(Clone, Debug, Default, Serialize)]
pub(crate) struct Document {
    pub(crate) version: u64,
    pub(crate) revision: u64,
    pub(crate) overrides: BTreeMap<String, Stored>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct RawDocument {
    version: u64,
    revision: u64,
    overrides: Option<BTreeMap<String, Option<Stored>>>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    /// What an editor starts from: the stored override, valid or not, else the default.
    pub text: String,
    pub overridden: bool,
    /// Why a stored override is not used; empty when it is.
    pub invalid: String,
    /// The default differs from the one the override was made against.
    pub default_changed: bool,
    pub updated_at: i64,
}

#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    pub states: HashMap<&'static str, State>,
    /// Why the file was ignored; empty when it is fine.
    pub error: String,
    pub revision: u64,
}

#[derive(Debug)]
pub enum SaveError {
    /// A change was made from a text that is no longer current.
    Conflict,
    Problems(Vec<Problem>),
    Write(String),
}

#[derive(Default)]
struct Inner {
    loaded: bool,
    stamp: Option<(SystemTime, u64)>,
    document: Document,
    snapshot: Snapshot,
    /// The overrides in use.
    valid: BTreeMap<String, String>,
}

/// A [`Source`] over one overrides file; the file need not exist.
pub struct Store {
    path: PathBuf,
    now: fn() -> i64,
    inner: Mutex<Inner>,
}

fn now_ms() -> i64 {
    SystemClock.now().timestamp().as_millisecond()
}

fn stat(path: &Path) -> Result<Option<(SystemTime, u64)>, FileError> {
    match Service::host().stat(path) {
        Ok(info) => Ok(Some((info.modified, info.size))),
        Err(error) if error.kind() == Kind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn read(path: &Path) -> Result<Document, String> {
    let (bytes, _) = Service::host()
        .read(path, MAX_FILE_BYTES)
        .map_err(|error| error.to_string())?;
    parse_document(&bytes)
}

/// An overrides file's bytes as its document.
pub(crate) fn parse_document(bytes: &[u8]) -> Result<Document, String> {
    let json: serde_json::Value =
        serde_json::from_slice(bytes).map_err(|error| error.to_string())?;
    if !json.is_object() {
        return Err("not a JSON object".into());
    }
    let raw: RawDocument = serde_json::from_value(json).map_err(|error| error.to_string())?;
    if raw.version != VERSION {
        return Err(format!("unsupported version {}", raw.version));
    }
    Ok(Document {
        version: raw.version,
        revision: raw.revision,
        overrides: raw
            .overrides
            .unwrap_or_default()
            .into_iter()
            .filter_map(|(id, stored)| Some((id, stored?)))
            .collect(),
    })
}

pub(crate) fn document_bytes(document: &Document) -> Result<Vec<u8>, String> {
    serde_json::to_vec(document).map_err(|error| error.to_string())
}

fn effective<'a>(valid: &'a BTreeMap<String, String>) -> impl Fn(&str) -> String + 'a {
    move |id| valid.get(id).cloned().unwrap_or_else(|| default_text(id))
}

impl Inner {
    fn refresh(&mut self, store: &Store) {
        let stamp = match stat(&store.path) {
            Ok(stamp) => stamp,
            Err(error) => {
                tracing::warn!(scope = "llmprompts", %error, "stat overrides");
                return;
            }
        };
        if self.loaded && stamp == self.stamp {
            return;
        }
        (self.loaded, self.stamp) = (true, stamp);
        self.document = Document {
            version: VERSION,
            ..Document::default()
        };
        self.snapshot.error.clear();
        if stamp.is_some() {
            match read(&store.path) {
                Ok(document) => {
                    self.document = document;
                    self.prune_unknown(store);
                }
                Err(error) => {
                    // The cause may quote the file, which holds the user's texts.
                    tracing::warn!(scope = "llmprompts", "overrides unreadable, using defaults");
                    self.snapshot.error = error;
                }
            }
        }
        self.rebuild();
    }

    /// Drops overrides of removed entries; a failed write keeps the pruned document in memory.
    fn prune_unknown(&mut self, store: &Store) {
        let mut next = self.document.clone();
        next.overrides.retain(|id, _| entry(id).is_some());
        if next.overrides.len() == self.document.overrides.len() {
            return;
        }
        let gone: Vec<&String> = self
            .document
            .overrides
            .keys()
            .filter(|id| !next.overrides.contains_key(*id))
            .collect();
        tracing::info!(
            scope = "llmprompts",
            ?gone,
            "dropping overrides of removed prompts"
        );
        next.revision = next.revision.saturating_add(1);
        if let Err(error) = self.write(store, next.clone()) {
            tracing::warn!(scope = "llmprompts", %error, "rewrite overrides");
            self.document = next;
        }
    }

    /// What every override resolves to.
    fn rebuild(&mut self) {
        let mut valid = BTreeMap::new();
        let mut invalid: HashMap<String, String> = HashMap::new();
        for (id, stored) in &self.document.overrides {
            if entry(id).is_none() {
                continue;
            }
            match validate_text(id, &stored.text, &default_text)
                .into_iter()
                .next()
            {
                Some(problem) => {
                    invalid.insert(id.clone(), problem.message);
                }
                None => {
                    valid.insert(id.clone(), stored.text.clone());
                }
            }
        }
        // An override that passes alone can still break an entry that includes it.
        while !valid.is_empty() {
            let problems = validate_changes(&valid, &default_text);
            let before = valid.len();
            for problem in problems {
                if valid.remove(&problem.id).is_some() {
                    invalid.insert(problem.id, problem.message);
                }
            }
            if valid.len() == before {
                break;
            }
        }
        self.valid = valid;
        self.snapshot.revision = self.document.revision;
        self.snapshot.states = entries()
            .iter()
            .map(|entry| {
                let state = match self.document.overrides.get(entry.id) {
                    Some(stored) => State {
                        text: stored.text.clone(),
                        overridden: true,
                        invalid: invalid.remove(entry.id).unwrap_or_default(),
                        default_changed: stored.default_hash != hash(entry.default),
                        updated_at: stored.updated_at,
                    },
                    None => State {
                        text: entry.default.to_owned(),
                        ..State::default()
                    },
                };
                (entry.id, state)
            })
            .collect();
    }

    fn write(&mut self, store: &Store, document: Document) -> Result<(), String> {
        let bytes = document_bytes(&document)?;
        Service::host_private()
            .write(&store.path, &bytes, &WriteOptions::default())
            .map_err(|error| error.to_string())?;
        self.document = document;
        self.snapshot.error.clear();
        match stat(&store.path) {
            Ok(stamp) => (self.loaded, self.stamp) = (true, stamp),
            Err(_) => self.loaded = false,
        }
        self.rebuild();
        Ok(())
    }
}

impl Store {
    pub fn new(path: PathBuf) -> Self {
        Self::with_clock(path, now_ms)
    }

    /// `now` stamps a saved override, in milliseconds since the epoch.
    pub fn with_clock(path: PathBuf, now: fn() -> i64) -> Self {
        Self {
            path,
            now,
            inner: Mutex::default(),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The state as the file says now.
    fn lock(&self) -> MutexGuard<'_, Inner> {
        let mut inner = kira_base::sync::lock(&self.inner);
        inner.refresh(self);
        inner
    }

    pub fn snapshot(&self) -> Snapshot {
        self.lock().snapshot.clone()
    }

    /// The overrides in use, and the file's revision.
    pub fn overrides(&self) -> (u64, BTreeMap<String, String>) {
        let inner = self.lock();
        (inner.snapshot.revision, inner.valid.clone())
    }

    /// Checks `text` as the text of `id`, against the effective text of the rest.
    pub fn validate(&self, id: &str, text: &str) -> Vec<Problem> {
        validate_text(id, text, &effective(&self.lock().valid))
    }

    /// Applies `changes` all or nothing. A text equal to the default removes the override.
    pub fn save(&self, changes: &[Change]) -> Result<Snapshot, SaveError> {
        let mut inner = self.lock();
        let mut changed = BTreeMap::new();
        let mut seen = HashSet::new();
        let mut problems = Vec::new();
        for change in changes {
            let id = change.id.as_str();
            let Some(entry) = entry(id) else {
                problems.push(unknown(id));
                continue;
            };
            if !seen.insert(entry.id) {
                problems.push(Problem {
                    id: id.to_owned(),
                    message: messages::LLM_PROMPTS_DUPLICATE_BODY.text().to_owned(),
                    line: 0,
                    col: 0,
                });
                continue;
            }
            let current = inner
                .snapshot
                .states
                .get(id)
                .map_or("", |s| s.text.as_str());
            if hash(current) != change.base_hash {
                return Err(SaveError::Conflict);
            }
            changed.insert(change.id.clone(), change.text.clone());
        }
        if problems.is_empty() {
            problems = validate_changes(&changed, &effective(&inner.valid));
        }
        if !problems.is_empty() {
            return Err(SaveError::Problems(problems));
        }
        let mut next = inner.document.clone();
        let mut dirty = false;
        for (id, text) in changed {
            let Some(entry) = entry(&id) else { continue };
            if text == entry.default {
                dirty |= next.overrides.remove(&id).is_some();
            } else if next
                .overrides
                .get(&id)
                .is_none_or(|stored| stored.text != text)
            {
                let stored = Stored {
                    text,
                    default_hash: hash(entry.default),
                    updated_at: (self.now)(),
                };
                next.overrides.insert(id, stored);
                dirty = true;
            }
        }
        if dirty {
            next.version = VERSION;
            next.revision = next.revision.saturating_add(1);
            inner.write(self, next).map_err(SaveError::Write)?;
        }
        Ok(inner.snapshot.clone())
    }
}

impl Source for Store {
    fn resolve(&self, id: &str) -> Resolved {
        match self.lock().valid.get(id) {
            Some(text) => Resolved {
                text: text.clone(),
                overridden: true,
            },
            None => Resolved {
                text: default_text(id),
                overridden: false,
            },
        }
    }

    /// The file's revision, 0 when it is absent or unreadable.
    fn revision(&self) -> u64 {
        self.lock().snapshot.revision
    }
}
