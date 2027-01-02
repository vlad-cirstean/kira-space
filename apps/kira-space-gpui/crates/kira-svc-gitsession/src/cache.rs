//! What a repository keeps of its reads.

use std::hash::Hash;
use std::sync::{Arc, Mutex};

use kira_base::byte_lru::{ByteLru, Options};
use kira_base::clock::SystemClock;
use kira_base::sync::lock;

/// The value read last, served only in the generation it was read in.
pub(crate) struct Slot<T>(Mutex<Option<(u64, T)>>);

impl<T: Clone> Default for Slot<T> {
    fn default() -> Self {
        Self(Mutex::new(None))
    }
}

impl<T: Clone> Slot<T> {
    pub(crate) fn get(&self, generation: u64) -> Option<T> {
        let held = lock(&self.0);
        let (read, value) = held.as_ref()?;
        (*read == generation).then(|| value.clone())
    }

    /// `generation` is the one taken before the read, so a change during it is not overwritten.
    pub(crate) fn set(&self, generation: u64, value: T) {
        *lock(&self.0) = Some((generation, value));
    }

    pub(crate) fn clear(&self) {
        *lock(&self.0) = None;
    }
}

/// A cache bounded by the sizes its entries are set with.
pub(crate) struct Lru<K, V> {
    held: Mutex<ByteLru<K, V>>,
    budget: u64,
}

impl<K: Hash + Eq + Clone, V: Clone> Lru<K, V> {
    /// An entry over `budget` is not kept and evicts nothing.
    pub(crate) fn new(budget: u64) -> Self {
        let options = Options {
            budget,
            max_share: 1,
            ..Options::default()
        };
        Self {
            held: Mutex::new(ByteLru::new(options, Arc::new(SystemClock))),
            budget,
        }
    }

    pub(crate) fn get(&self, key: &K) -> Option<V> {
        lock(&self.held).get(key).cloned()
    }

    pub(crate) fn set(&self, key: K, value: V, bytes: u64) {
        lock(&self.held).set(key, value, bytes, ());
    }

    pub(crate) fn clear(&self) {
        let mut held = lock(&self.held);
        held.set_budget(0);
        held.set_budget(self.budget);
    }
}
