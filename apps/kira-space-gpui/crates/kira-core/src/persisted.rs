//! Values the web keeps in local storage, under the same keys and as the same JSON.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use gpui::{App, Global};
use kira_wire::Json;
use serde::Serialize;
use serde::de::DeserializeOwned;

/// Where the values stay. `None` removes a value.
pub trait Storage {
    fn get(&self, key: &str) -> Option<Json>;
    fn set(&self, key: &str, value: Option<Json>);
    /// Every value, as a test reads it back.
    fn entries(&self) -> BTreeMap<String, Json>;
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

    pub fn write<T: Serialize>(key: &str, value: &T, cx: &App) -> serde_json::Result<()> {
        let value = serde_json::to_value(value)?;
        cx.global::<Self>().0.set(key, Some(value));
        Ok(())
    }
}
