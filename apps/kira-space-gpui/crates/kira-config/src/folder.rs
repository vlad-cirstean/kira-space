//! One config folder: files of one extension, one item per file.

use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use kira_files::watch::ServiceWatchError;
use kira_files::{FileError, FileKind, Kind, Service, WriteOptions};
use regex::Regex;
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::docs::{DOCS_FILE, DocModel, render_agents_md};
use crate::problem::Message;
use crate::projection::Projection;
use crate::schema::Decode;
use crate::view::{FileView, problem_view};
use crate::watch::{FolderWatch, is_config_name, watch_dir};
use crate::{ConfigError, MAX_FILE_BYTES, Problem, text_hash};

/// One file's state. `value` is that of the current text, or the last good one when `problem` is
/// set.
#[derive(Clone, Debug)]
pub struct Entry<T> {
    pub file: String,
    pub path: PathBuf,
    pub hash: String,
    pub value: Option<T>,
    pub problem: Option<Problem>,
}

pub struct Options<T> {
    pub dir: PathBuf,
    pub ext: String,
    /// Valid file names for reads and writes.
    pub name: Option<Regex>,
    pub decode: Box<dyn Decode<T>>,
    pub projection: Box<dyn Projection>,
    /// Milliseconds since the Unix epoch.
    pub now: Box<dyn Fn() -> i64 + Send + Sync>,
}

pub struct Folder<T> {
    options: Options<T>,
    /// Serializes saves.
    save: Mutex<()>,
    /// File to the hash a warning was logged for.
    warned: Mutex<HashMap<String, String>>,
}

/// The last good values, read at most once and only when needed.
struct LastGood<'a> {
    projection: &'a dyn Projection,
    values: OnceCell<HashMap<String, String>>,
}

impl<'a> LastGood<'a> {
    fn new(projection: &'a dyn Projection) -> Self {
        Self {
            projection,
            values: OnceCell::new(),
        }
    }

    fn get(&self) -> &HashMap<String, String> {
        self.values.get_or_init(|| {
            self.projection.snapshot().unwrap_or_else(|error| {
                tracing::warn!(scope = "config", %error, "config: read last good");
                HashMap::new()
            })
        })
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl<T: Serialize + DeserializeOwned> Folder<T> {
    pub fn new(options: Options<T>) -> Self {
        Self {
            options,
            save: Mutex::new(()),
            warned: Mutex::default(),
        }
    }

    pub fn dir(&self) -> &Path {
        &self.options.dir
    }

    fn visible(&self, name: &str) -> bool {
        is_config_name(name, &self.options.ext)
    }

    /// Whether `file` is a bare name of a config file.
    fn is_file(&self, file: &str) -> bool {
        !file.contains('/') && self.visible(file)
    }

    fn path(&self, file: &str) -> Result<PathBuf, ConfigError> {
        let named = self.options.name.as_ref().is_none_or(|n| n.is_match(file));
        if !named || !self.is_file(file) {
            return Err(ConfigError::Invalid(format!("file name {file:?}")));
        }
        Ok(self.options.dir.join(file))
    }

    /// The files by name, keeping the last good value of an invalid one and forgetting gone ones.
    /// A missing folder is empty.
    pub fn list(&self) -> Vec<Entry<T>> {
        let found = match Service::host().read_dir(&self.options.dir) {
            Ok(found) => found,
            Err(error) if error.kind() == Kind::NotFound => Vec::new(),
            Err(error) => {
                tracing::warn!(scope = "config", dir = %self.options.dir.display(), %error, "config: read dir");
                return Vec::new();
            }
        };
        let mut names: Vec<String> = found
            .into_iter()
            .filter(|e| e.info.kind == FileKind::File)
            .filter_map(|e| e.name.into_string().ok())
            .filter(|name| self.visible(name))
            .collect();
        names.sort();
        let last = LastGood::new(self.options.projection.as_ref());
        let out = names.iter().map(|name| self.entry(name, &last)).collect();
        let present: HashSet<&str> = names.iter().map(String::as_str).collect();
        for file in last.get().keys() {
            if !present.contains(file.as_str())
                && let Err(error) = self.options.projection.forget(file)
            {
                tracing::warn!(scope = "config", file = %file, %error, "config: forget");
            }
        }
        out
    }

    /// One file; `None` when it does not exist or the name is not a config file name.
    pub fn get(&self, file: &str) -> Option<Entry<T>> {
        if !self.is_file(file) {
            return None;
        }
        Service::host().stat(&self.options.dir.join(file)).ok()?;
        Some(self.entry(file, &LastGood::new(self.options.projection.as_ref())))
    }

    /// The file's text and its hash.
    pub fn read(&self, file: &str) -> Result<(Vec<u8>, String), ConfigError> {
        let path = self.path(file)?;
        let (text, _) = Service::host()
            .read(&path, MAX_FILE_BYTES as u64)
            .map_err(read_error)?;
        let hash = text_hash(&text);
        Ok((text, hash))
    }

    /// Writes `text`, valid or not, keeping the last good value in use. A non-empty `base_hash`
    /// must be that of the current text.
    pub fn save(&self, file: &str, base_hash: &str, text: &[u8]) -> Result<Entry<T>, ConfigError> {
        let path = self.path(file)?;
        if text.len() > MAX_FILE_BYTES {
            return Err(ConfigError::Invalid(ConfigError::TooLarge.to_string()));
        }
        let _guard = lock(&self.save);
        if !base_hash.is_empty() {
            let current = match Service::host().read(&path, 0) {
                Ok((current, _)) => current,
                Err(error) if error.kind() == Kind::NotFound => Vec::new(),
                Err(error) => return Err(ConfigError::File(error)),
            };
            if text_hash(&current) != base_hash {
                return Err(ConfigError::Conflict);
            }
        }
        Service::host()
            .write(&path, text, &WriteOptions::default())
            .map_err(ConfigError::File)?;
        self.get(file)
            .ok_or_else(|| ConfigError::NotFound(file.to_owned()))
    }

    /// Applies `change` to the file's current text and saves the result. A file with a problem is
    /// refused, as is a result `check` (else the folder's decode) rejects; a conflicting save is
    /// retried once. The caller serializes edits of one file.
    pub fn edit(
        &self,
        file: &str,
        mut change: impl FnMut(&[u8]) -> Result<Vec<u8>, ConfigError>,
        check: Option<&dyn Decode<T>>,
    ) -> Result<Entry<T>, ConfigError> {
        let check = check.unwrap_or(self.options.decode.as_ref());
        let mut retried = false;
        loop {
            let entry = self
                .get(file)
                .ok_or_else(|| ConfigError::NotFound(file.to_owned()))?;
            if let Some(problem) = entry.problem {
                return Err(ConfigError::Broken {
                    file: file.to_owned(),
                    line: problem.line,
                });
            }
            let (text, hash) = self.read(file)?;
            let changed = change(&text)?;
            if let Err(problem) = check.decode(file, &changed) {
                return Err(ConfigError::EditBreaks(problem));
            }
            match self.save(file, &hash, &changed) {
                Err(ConfigError::Conflict) if !retried => retried = true,
                saved => return saved,
            }
        }
    }

    /// The file as an editor opens it; `None` as for [`Folder::get`].
    pub fn view(&self, file: &str) -> Option<FileView> {
        self.get(file).map(|entry| self.view_of(&entry))
    }

    /// `entry`'s editor view; reads the text again.
    pub fn view_of(&self, entry: &Entry<T>) -> FileView {
        let mut view = FileView {
            file: entry.file.clone(),
            path: entry.path.clone(),
            hash: entry.hash.clone(),
            problem: entry.problem.as_ref().map(problem_view),
            last_good: entry.problem.is_some() && entry.value.is_some(),
            ..FileView::default()
        };
        if let Ok((text, hash)) = self.read(&entry.file)
            && let Ok(text) = String::from_utf8(text)
        {
            (view.text, view.hash, view.editable) = (text, hash, true);
        }
        view
    }

    /// Writes `AGENTS.md` into the folder when its text differs, creating the folder if missing.
    pub fn write_docs(&self, model: &DocModel) -> Result<(), FileError> {
        let path = self.options.dir.join(DOCS_FILE);
        let out = render_agents_md(model);
        if Service::host()
            .read(&path, 0)
            .is_ok_and(|(current, _)| current == out.as_bytes())
        {
            return Ok(());
        }
        Service::host().write(&path, out.as_bytes(), &WriteOptions::default())?;
        Ok(())
    }

    /// [`watch_dir`] on this folder.
    pub fn watch(
        &self,
        on_change: impl FnMut() + Send + 'static,
    ) -> Result<(FolderWatch, impl Future<Output = ()> + Send + 'static), ServiceWatchError> {
        watch_dir(&self.options.dir, &self.options.ext, on_change)
    }

    fn entry(&self, file: &str, last: &LastGood<'_>) -> Entry<T> {
        let path = self.options.dir.join(file);
        let (hash, decoded) = match Service::host().read(&path, MAX_FILE_BYTES as u64) {
            Ok((text, _)) => (text_hash(&text), self.options.decode.decode(file, &text)),
            Err(error) => {
                let detail = error.to_string();
                let problem = Message::Unreadable { detail: &detail }.problem();
                (String::new(), Err(problem))
            }
        };
        let (value, problem) = match decoded {
            Ok(value) => {
                self.record(file, &value, last);
                (Some(value), None)
            }
            Err(problem) => {
                self.warn_once(file, &hash, &problem);
                let previous = last
                    .get()
                    .get(file)
                    .and_then(|json| serde_json::from_str(json).ok());
                (previous, Some(problem))
            }
        };
        Entry {
            file: file.to_owned(),
            path,
            hash,
            value,
            problem,
        }
    }

    fn warn_once(&self, file: &str, hash: &str, problem: &Problem) {
        let previous = lock(&self.warned).insert(file.to_owned(), hash.to_owned());
        if previous.as_deref() != Some(hash) {
            tracing::warn!(
                scope = "config",
                file,
                line = problem.line,
                "config: invalid file, keeping last good"
            );
        }
    }

    fn record(&self, file: &str, value: &T, last: &LastGood<'_>) {
        let json = match serde_json::to_string(value) {
            Ok(json) => json,
            Err(error) => {
                tracing::warn!(scope = "config", file, %error, "config: encode");
                return;
            }
        };
        if last.get().get(file) == Some(&json) {
            return;
        }
        let now = (self.options.now)();
        if let Err(error) = self.options.projection.record(file, &json, now) {
            tracing::warn!(scope = "config", file, %error, "config: record");
        }
    }
}

fn read_error(error: FileError) -> ConfigError {
    if error.kind() == Kind::TooLarge {
        ConfigError::TooLarge
    } else {
        ConfigError::File(error)
    }
}

#[cfg(test)]
mod tests;
