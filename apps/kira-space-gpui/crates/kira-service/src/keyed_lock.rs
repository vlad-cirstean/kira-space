//! An async lock per key, whose entry lives only while someone holds or waits for it.

use std::collections::HashMap;
use std::hash::Hash;
use std::sync::{Arc, Mutex};

use kira_base::sync::lock;
use tokio::sync::{Mutex as AsyncMutex, OwnedMutexGuard};

type Entries<K> = Arc<Mutex<HashMap<K, Entry>>>;

#[derive(Default)]
struct Entry {
    lock: Arc<AsyncMutex<()>>,
    /// Holders and waiters.
    users: usize,
}

pub struct KeyedLock<K> {
    entries: Entries<K>,
}

impl<K> Default for KeyedLock<K> {
    fn default() -> Self {
        Self {
            entries: Arc::default(),
        }
    }
}

/// One user of a key's entry. Dropping it, held or still waiting, may drop the entry.
struct Ticket<K: Hash + Eq> {
    entries: Entries<K>,
    key: K,
}

impl<K: Hash + Eq> Drop for Ticket<K> {
    fn drop(&mut self) {
        let mut entries = lock(&self.entries);
        if let Some(entry) = entries.get_mut(&self.key) {
            entry.users -= 1;
            if entry.users == 0 {
                entries.remove(&self.key);
            }
        }
    }
}

/// Holds one key until it is dropped.
#[must_use]
pub struct KeyedGuard<K: Hash + Eq> {
    // Released before the ticket, which may drop the entry.
    _held: OwnedMutexGuard<()>,
    _ticket: Ticket<K>,
}

impl<K: Hash + Eq + Clone> KeyedLock<K> {
    pub async fn lock(&self, key: K) -> KeyedGuard<K> {
        let mutex = {
            let mut entries = lock(&self.entries);
            let entry = entries.entry(key.clone()).or_default();
            entry.users += 1;
            Arc::clone(&entry.lock)
        };
        let ticket = Ticket {
            entries: Arc::clone(&self.entries),
            key,
        };
        KeyedGuard {
            _held: mutex.lock_owned().await,
            _ticket: ticket,
        }
    }

    /// Every key of `keys` once, taken in sorted order so two such callers never wait on each
    /// other.
    pub async fn lock_all(&self, mut keys: Vec<K>) -> Vec<KeyedGuard<K>>
    where
        K: Ord,
    {
        keys.sort_unstable();
        keys.dedup();
        let mut held = Vec::with_capacity(keys.len());
        for key in keys {
            held.push(self.lock(key).await);
        }
        held
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use futures_util::future::join_all;
    use futures_util::{FutureExt, poll};

    use super::*;

    #[tokio::test]
    async fn a_dropped_waiter_frees_its_entry() {
        let keys = KeyedLock::default();
        let held = keys.lock("a").await;
        let mut waiter = keys.lock("a").boxed();
        assert!(poll!(&mut waiter).is_pending());
        drop(held);
        drop(waiter);
        assert!(lock(&keys.entries).is_empty());
    }

    #[tokio::test]
    async fn one_key_never_overlaps_and_two_keys_do() {
        let keys = KeyedLock::default();
        let inside = [AtomicUsize::new(0), AtomicUsize::new(0)];
        let most = [AtomicUsize::new(0), AtomicUsize::new(0)];
        let both = AtomicUsize::new(0);
        join_all((0..200).map(|turn| {
            let (keys, inside, most, both) = (&keys, &inside, &most, &both);
            async move {
                let at = turn % 2;
                let _held = keys.lock(at).await;
                let now = inside[at].fetch_add(1, Ordering::SeqCst) + 1;
                most[at].fetch_max(now, Ordering::SeqCst);
                tokio::task::yield_now().await;
                if inside[1 - at].load(Ordering::SeqCst) > 0 {
                    both.fetch_add(1, Ordering::SeqCst);
                }
                inside[at].fetch_sub(1, Ordering::SeqCst);
            }
        }))
        .await;
        assert_eq!(most.map(AtomicUsize::into_inner), [1, 1]);
        assert!(both.into_inner() > 0);
        assert!(lock(&keys.entries).is_empty());
    }

    #[tokio::test]
    async fn lock_all_takes_each_key_once() {
        let keys = KeyedLock::default();
        let held = keys.lock_all(vec!["b", "a", "b"]).await;
        assert_eq!(held.len(), 2);
        drop(held);
        assert!(lock(&keys.entries).is_empty());
    }
}
