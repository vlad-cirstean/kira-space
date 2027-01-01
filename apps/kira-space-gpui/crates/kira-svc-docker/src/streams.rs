//! Streams a window opened, by the id it chose: each ends with its own close, with its window, or
//! with the engine.

use std::collections::HashMap;
use std::collections::hash_map::Entry as Slot;
use std::sync::{Arc, Mutex};

use kira_base::sync::lock;
use tokio_util::sync::CancellationToken;

struct Entry<V> {
    window: String,
    token: CancellationToken,
    /// `None` while the engine is still being asked.
    value: Option<Arc<V>>,
}

pub(crate) struct Open<V>(Mutex<HashMap<String, Entry<V>>>);

impl<V> Default for Open<V> {
    fn default() -> Self {
        Self(Mutex::default())
    }
}

impl<V> Open<V> {
    /// False when `id` is taken. `token` ends the stream.
    pub(crate) fn reserve(&self, id: &str, window: &str, token: CancellationToken) -> bool {
        match lock(&self.0).entry(id.to_owned()) {
            Slot::Occupied(_) => false,
            Slot::Vacant(slot) => {
                slot.insert(Entry {
                    window: window.to_owned(),
                    token,
                    value: None,
                });
                true
            }
        }
    }

    /// Publishes what [`Self::reserve`] held `id` for. False when it was closed meanwhile.
    ///
    /// Every close cancels its token, so an entry under `id` is the caller's while `token` lives.
    pub(crate) fn register(&self, id: &str, token: &CancellationToken, value: Arc<V>) -> bool {
        match lock(&self.0).get_mut(id) {
            Some(entry) if !token.is_cancelled() => {
                entry.value = Some(value);
                true
            }
            _ => false,
        }
    }

    pub(crate) fn get(&self, id: &str) -> Option<Arc<V>> {
        lock(&self.0).get(id)?.value.clone()
    }

    /// Removes a stream that ended by itself, unless its id is another's by now.
    pub(crate) fn finish(&self, id: &str, token: &CancellationToken) {
        let mut open = lock(&self.0);
        if !token.is_cancelled() {
            open.remove(id);
        }
    }

    fn end(&self, matches: impl Fn(&str, &Entry<V>) -> bool) {
        lock(&self.0).retain(|id, entry| {
            let ends = matches(id, entry);
            if ends {
                entry.token.cancel();
            }
            !ends
        });
    }

    /// Closes `id`; with `published`, only once it is registered.
    pub(crate) fn close(&self, id: &str, published: bool) {
        self.end(|open, entry| open == id && (!published || entry.value.is_some()));
    }

    pub(crate) fn close_window(&self, window: &str) {
        self.end(|_, entry| entry.window == window);
    }

    /// With `published`, one still being opened is left.
    pub(crate) fn end_all(&self, published: bool) {
        self.end(|_, entry| !published || entry.value.is_some());
    }
}
