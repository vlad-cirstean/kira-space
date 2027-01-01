//! `apply.json`: the record of a write that may be cut short.

use std::path::{Component, Path, PathBuf};

use kira_files::{Kind, Service, WriteOptions};
use serde::Deserialize;

use crate::modules::SYNC_MODULES;
use crate::settings::sync_dir;
use crate::state::{array, indented, object, quoted};

pub const FILE: &str = "apply.json";
pub const APPLYING: &str = "applying";
pub const COMMITTED: &str = "committed";
pub const BACKUP_PREFIX: &str = "configsync-";

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct JournalEntry {
    pub module: String,
    pub file: String,
    pub existed: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Journal {
    pub state: String,
    /// The folder holding the replaced files, empty when none.
    pub backup: String,
    pub commit: String,
    pub applied_at: String,
    #[serde(deserialize_with = "nullable")]
    pub files: Vec<JournalEntry>,
}

fn nullable<'de, D: serde::Deserializer<'de>>(de: D) -> Result<Vec<JournalEntry>, D::Error> {
    Option::deserialize(de).map(Option::unwrap_or_default)
}

pub fn path(home: &Path) -> PathBuf {
    sync_dir(home).join(FILE)
}

/// A journal with no file writes `null`, as Go writes its empty list.
pub fn encode(journal: &Journal) -> Result<String, String> {
    let files = if journal.files.is_empty() {
        "null".to_owned()
    } else {
        array(journal.files.iter().map(|entry| {
            object(&[
                ("module", quoted(&entry.module)),
                ("file", quoted(&entry.file)),
                ("existed", entry.existed.to_string()),
            ])
        }))
    };
    indented(&object(&[
        ("state", quoted(&journal.state)),
        ("backup", quoted(&journal.backup)),
        ("commit", quoted(&journal.commit)),
        ("appliedAt", quoted(&journal.applied_at)),
        ("files", files),
    ]))
}

pub fn write(home: &Path, journal: &Journal) -> Result<(), String> {
    let text = encode(journal)?;
    Service::host()
        .write(&path(home), text.as_bytes(), &WriteOptions::default())
        .map(drop)
        .map_err(|error| error.to_string())
}

fn one_name(name: &str) -> bool {
    let mut parts = Path::new(name).components();
    matches!(
        (parts.next(), parts.next()),
        (Some(Component::Normal(only)), None) if only == name
    )
}

/// Refuses a journal that would touch anything outside a module folder and the backups.
fn check(home: &Path, journal: &Journal) -> Result<(), String> {
    for entry in &journal.files {
        if !SYNC_MODULES.contains(&entry.module.as_str()) || !one_name(&entry.file) {
            return Err("configsync: the journal names a file outside the modules".to_owned());
        }
    }
    let backup = Path::new(&journal.backup);
    let inside = backup.parent() == Some(home.join("backups").as_path())
        && backup
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with(BACKUP_PREFIX));
    let needed = journal.files.iter().any(|entry| entry.existed);
    if !inside && (needed || !journal.backup.is_empty()) {
        return Err("configsync: the journal names a backup outside the backups".to_owned());
    }
    Ok(())
}

/// The journal left behind, none when the last apply ended.
pub fn read(home: &Path) -> Result<Option<Journal>, String> {
    let bytes = match Service::host().read(&path(home), 0) {
        Ok((bytes, _)) => bytes,
        Err(error) if error.kind() == Kind::NotFound => return Ok(None),
        Err(error) => return Err(error.to_string()),
    };
    let journal: Journal =
        serde_json::from_slice(&bytes).map_err(|_| "configsync: unreadable journal".to_owned())?;
    check(home, &journal)?;
    Ok(Some(journal))
}
