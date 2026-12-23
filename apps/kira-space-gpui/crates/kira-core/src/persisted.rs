//! Values the web keeps in local storage, under the same keys and as the same JSON.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gpui::{App, BackgroundExecutor, ForegroundExecutor, Global};
use kira_wire::Json;
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::log;

/// Where the values stay. `None` removes a value.
pub trait Storage {
    fn get(&self, key: &str) -> Option<Json>;
    fn set(&self, key: &str, value: Option<Json>);
    /// Every value, as a test reads it back.
    fn entries(&self) -> BTreeMap<String, Json>;
    /// Writes what waits now. Called before the app ends.
    fn flush(&self) {}
}

/// Values that live as long as the app, for tests.
#[derive(Default)]
pub struct MemoryStorage(RefCell<BTreeMap<String, Json>>);

impl MemoryStorage {
    pub fn new(entries: BTreeMap<String, Json>) -> Self {
        Self(RefCell::new(entries))
    }
}

impl Storage for MemoryStorage {
    fn get(&self, key: &str) -> Option<Json> {
        self.0.borrow().get(key).cloned()
    }

    fn set(&self, key: &str, value: Option<Json>) {
        let mut entries = self.0.borrow_mut();
        match value {
            Some(value) => entries.insert(key.to_owned(), value),
            None => entries.remove(key),
        };
    }

    fn entries(&self) -> BTreeMap<String, Json> {
        self.0.borrow().clone()
    }
}

/// How long a change waits for further ones before the file is written.
const WRITE_DELAY: Duration = Duration::from_millis(150);

struct FileState {
    entries: BTreeMap<String, Json>,
    /// A write is queued.
    scheduled: bool,
    /// Counts changes; a write carries the count of the entries it holds.
    generation: u64,
}

/// The one writer of the file, holding the generation that landed last. An older write that
/// comes late skips, so the newest bytes always stay.
type Writer = Arc<Mutex<u64>>;

fn write_generation(writer: &Writer, path: &Path, generation: u64, bytes: &[u8]) {
    let mut landed = writer
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if *landed >= generation {
        return;
    }
    match replace_file(path, bytes) {
        Ok(()) => *landed = generation,
        Err(error) => log::error("persisted", "cannot save settings", Some(&error)),
    }
}

/// Values in one JSON file of the data directory. Starts empty when the file is missing; one that
/// does not parse is kept as `.json.bad`. A change is written after a quiet moment, by replacing
/// the file whole. A file that could not be read or kept is never replaced: changes then last for
/// the run only.
pub struct FileStorage {
    path: PathBuf,
    delay: Duration,
    /// The old file is still the only copy of its values.
    read_only: bool,
    state: Rc<RefCell<FileState>>,
    writer: Writer,
    foreground: ForegroundExecutor,
    background: BackgroundExecutor,
}

impl FileStorage {
    pub fn open(path: PathBuf, cx: &App) -> Self {
        Self::open_with(path, WRITE_DELAY, cx)
    }

    fn open_with(path: PathBuf, delay: Duration, cx: &App) -> Self {
        let mut read_only = false;
        let entries = match std::fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|error| {
                let kept = path.with_extension("json.bad");
                match std::fs::rename(&path, &kept) {
                    Ok(()) => log::warn(
                        "persisted",
                        "saved settings do not parse, kept as .json.bad and starting empty",
                        Some(&error),
                    ),
                    Err(rename) => {
                        read_only = true;
                        log::error(
                            "persisted",
                            "saved settings do not parse and cannot be kept, not saving",
                            Some(&rename),
                        );
                    }
                }
                BTreeMap::new()
            }),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => BTreeMap::new(),
            Err(error) => {
                read_only = true;
                log::warn(
                    "persisted",
                    "cannot read saved settings, starting empty and not saving",
                    Some(&error),
                );
                BTreeMap::new()
            }
        };
        Self {
            path,
            delay,
            read_only,
            state: Rc::new(RefCell::new(FileState {
                entries,
                scheduled: false,
                generation: 0,
            })),
            writer: Arc::new(Mutex::new(0)),
            foreground: cx.foreground_executor().clone(),
            background: cx.background_executor().clone(),
        }
    }

    fn schedule(&self) {
        if self.read_only {
            return;
        }
        if std::mem::replace(&mut self.state.borrow_mut().scheduled, true) {
            return;
        }
        let state = self.state.clone();
        let writer = self.writer.clone();
        let path = self.path.clone();
        let background = self.background.clone();
        let wait = self.background.timer(self.delay);
        self.foreground
            .spawn(async move {
                wait.await;
                let (generation, bytes) = {
                    let mut state = state.borrow_mut();
                    state.scheduled = false;
                    (state.generation, serde_json::to_vec(&state.entries))
                };
                match bytes {
                    Ok(bytes) => background
                        .spawn(async move { write_generation(&writer, &path, generation, &bytes) })
                        .detach(),
                    Err(error) => log::error("persisted", "cannot encode settings", Some(&error)),
                }
            })
            .detach();
    }
}

impl Storage for FileStorage {
    fn get(&self, key: &str) -> Option<Json> {
        self.state.borrow().entries.get(key).cloned()
    }

    fn set(&self, key: &str, value: Option<Json>) {
        {
            let mut state = self.state.borrow_mut();
            match value {
                Some(value) => state.entries.insert(key.to_owned(), value),
                None => state.entries.remove(key),
            };
            state.generation += 1;
        }
        self.schedule();
    }

    fn entries(&self) -> BTreeMap<String, Json> {
        self.state.borrow().entries.clone()
    }

    fn flush(&self) {
        if self.read_only {
            return;
        }
        let (generation, bytes) = {
            let state = self.state.borrow();
            (state.generation, serde_json::to_vec(&state.entries))
        };
        match bytes {
            // Waits for a background write in flight, then writes unless that one was as new.
            Ok(bytes) => write_generation(&self.writer, &self.path, generation, &bytes),
            Err(error) => log::error("persisted", "cannot encode settings", Some(&error)),
        }
    }
}

/// A reader sees the old file or the new one, never half of it.
fn replace_file(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let partial = path.with_extension("json.partial");
    let mut file = std::fs::File::create(&partial)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    std::fs::rename(&partial, path)
}

/// The app's storage, set at boot.
#[derive(Clone)]
pub struct Persisted(pub Rc<dyn Storage>);

impl Global for Persisted {}

impl Persisted {
    /// The value of `key`; `None` when there is none or it has another shape.
    pub fn read<T: DeserializeOwned>(key: &str, cx: &App) -> Option<T> {
        let stored = cx.global::<Self>().0.get(key)?;
        serde_json::from_value(stored).ok()
    }

    pub fn remove(key: &str, cx: &App) {
        cx.global::<Self>().0.set(key, None);
    }

    /// Writes what waits. Call before the app ends.
    pub fn flush(cx: &App) {
        cx.global::<Self>().0.flush();
    }

    pub fn write<T: Serialize>(key: &str, value: &T, cx: &App) -> serde_json::Result<()> {
        let value = serde_json::to_value(value)?;
        cx.global::<Self>().0.set(key, Some(value));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::time::Duration;

    use gpui::TestAppContext;
    use serde_json::json;

    use super::{FileStorage, Storage, write_generation};

    fn scratch() -> PathBuf {
        std::env::temp_dir()
            .join(format!("kira-persisted-{}", crate::ids::new_uuid()))
            .join("ui.json")
    }

    fn open_scratch(cx: &mut TestAppContext) -> (PathBuf, FileStorage) {
        let path = scratch();
        let storage =
            cx.update(|cx| FileStorage::open_with(path.clone(), Duration::from_millis(150), cx));
        (path, storage)
    }

    #[gpui::test]
    fn writes_once_after_a_quiet_moment(cx: &mut TestAppContext) {
        let (path, storage) = open_scratch(cx);
        storage.set("kira.a", Some(json!(1)));
        storage.set("kira.b", Some(json!("x")));
        cx.executor().advance_clock(Duration::from_millis(100));
        cx.run_until_parked();
        assert!(!path.exists());
        cx.executor().advance_clock(Duration::from_millis(100));
        cx.run_until_parked();
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&text).unwrap(),
            json!({"kira.a": 1, "kira.b": "x"})
        );
        let reopened = cx.update(|cx| FileStorage::open(path.clone(), cx));
        assert_eq!(reopened.get("kira.b"), Some(json!("x")));
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[gpui::test]
    fn flush_writes_at_once_and_a_bad_file_starts_empty(cx: &mut TestAppContext) {
        let path = scratch();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "not json").unwrap();
        let storage = cx.update(|cx| FileStorage::open(path.clone(), cx));
        assert!(storage.entries().is_empty());
        assert_eq!(
            std::fs::read_to_string(path.with_extension("json.bad")).unwrap(),
            "not json",
            "the bad file is kept"
        );
        storage.set("kira.a", Some(json!(true)));
        storage.flush();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            r#"{"kira.a":true}"#
        );
        storage.set("kira.a", None);
        storage.flush();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{}");
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[gpui::test]
    fn a_file_that_cannot_be_kept_is_never_replaced(cx: &mut TestAppContext) {
        let path = scratch();
        // The rename to `.json.bad` fails: a directory stands there.
        std::fs::create_dir_all(path.with_extension("json.bad").join("x")).unwrap();
        std::fs::write(&path, "not json").unwrap();
        let storage = cx.update(|cx| FileStorage::open(path.clone(), cx));
        storage.set("kira.a", Some(json!(1)));
        cx.executor().advance_clock(Duration::from_millis(200));
        cx.run_until_parked();
        storage.flush();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "not json");
        assert_eq!(storage.get("kira.a"), Some(json!(1)));
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn a_late_older_write_never_replaces_a_newer_one() {
        let path = scratch();
        let writer = super::Writer::default();
        write_generation(&writer, &path, 2, b"new");
        write_generation(&writer, &path, 1, b"old");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "new");
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[gpui::test]
    fn a_flush_after_the_write_started_still_ends_with_the_newest_bytes(cx: &mut TestAppContext) {
        let (path, storage) = open_scratch(cx);
        storage.set("kira.a", Some(json!(1)));
        cx.executor().advance_clock(Duration::from_millis(200));
        cx.run_until_parked();
        storage.set("kira.a", Some(json!(2)));
        storage.flush();
        cx.executor().advance_clock(Duration::from_millis(200));
        cx.run_until_parked();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), r#"{"kira.a":2}"#);
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }
}
