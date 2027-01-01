//! A cache bounded by bytes, oldest out first, as Go's `internal/bytelru`. The owner's lock guards
//! it.

use std::hash::Hash;
use std::sync::Arc;
use std::time::Instant;

use lru::LruCache;

use crate::clock::Clock;

/// Called for each refused `set` with the key, its bytes, the budget and its meta.
type OnRefuse<K, M> = Box<dyn Fn(&K, u64, u64, &M) + Send>;

/// The budget and the oversize policy.
pub struct Options<K, M> {
    pub budget: u64,
    /// `set` refuses an entry over `budget / max_share` bytes without evicting anything; 0 never
    /// refuses.
    pub max_share: u64,
    /// Eviction never drops the entry just set, so a lone entry may exceed the budget.
    pub keep_newest: bool,
    pub on_refuse: Option<OnRefuse<K, M>>,
}

impl<K, M> Default for Options<K, M> {
    fn default() -> Self {
        Self {
            budget: 0,
            max_share: 0,
            keep_newest: false,
            on_refuse: None,
        }
    }
}

pub struct Entry<V, M> {
    pub value: V,
    pub bytes: u64,
    /// When the entry was set; `update` keeps it.
    pub at: Instant,
    pub meta: M,
}

pub struct ByteLru<K, V, M = ()> {
    options: Options<K, M>,
    clock: Arc<dyn Clock>,
    total: u64,
    order: LruCache<K, Entry<V, M>>,
}

impl<K: Hash + Eq + Clone, V, M> ByteLru<K, V, M> {
    pub fn new(options: Options<K, M>, clock: Arc<dyn Clock>) -> Self {
        Self {
            options,
            clock,
            total: 0,
            order: LruCache::unbounded(),
        }
    }

    pub fn bytes(&self) -> u64 {
        self.total
    }

    pub fn len(&self) -> usize {
        self.order.len()
    }

    pub fn is_empty(&self) -> bool {
        self.order.is_empty()
    }

    pub fn budget(&self) -> u64 {
        self.options.budget
    }

    /// Sets the byte budget and evicts down to it at once.
    pub fn set_budget(&mut self, budget: u64) {
        self.options.budget = budget;
        self.evict();
    }

    /// A hit moves the entry to the newest end.
    pub fn get(&mut self, key: &K) -> Option<&V> {
        self.order.get(key).map(|entry| &entry.value)
    }

    /// Stores at the newest end, then evicts to budget; a set again replaces the entry and stamps a
    /// new time. False when `max_share` refuses the entry.
    pub fn set(&mut self, key: K, value: V, bytes: u64, meta: M) -> bool {
        let Options {
            budget,
            max_share,
            ref on_refuse,
            ..
        } = self.options;
        if max_share > 0 && bytes > budget / max_share {
            if let Some(refused) = on_refuse {
                refused(&key, bytes, budget, &meta);
            }
            return false;
        }
        self.delete(&key);
        let entry = Entry {
            value,
            bytes,
            at: self.clock.instant(),
            meta,
        };
        self.order.put(key, entry);
        self.total += bytes;
        self.evict();
        true
    }

    /// Replaces an entry's value and size, keeping its time and its place in the order.
    pub fn update(&mut self, key: &K, value: V, bytes: u64) -> bool {
        let Some(entry) = self.order.peek_mut(key) else {
            return false;
        };
        self.total = self.total - entry.bytes + bytes;
        entry.value = value;
        entry.bytes = bytes;
        self.evict();
        true
    }

    pub fn delete(&mut self, key: &K) -> bool {
        let Some(entry) = self.order.pop(key) else {
            return false;
        };
        self.total -= entry.bytes;
        true
    }

    /// Removes every entry whose meta satisfies `gone` and returns the count.
    pub fn delete_where(&mut self, gone: impl Fn(&M) -> bool) -> usize {
        let keys: Vec<K> = self
            .order
            .iter()
            .filter(|(_, entry)| gone(&entry.meta))
            .map(|(key, _)| key.clone())
            .collect();
        for key in &keys {
            self.delete(key);
        }
        keys.len()
    }

    pub fn clear(&mut self) {
        self.order.clear();
        self.total = 0;
    }

    /// Oldest first.
    pub fn entries(&self) -> impl Iterator<Item = (&K, &Entry<V, M>)> {
        self.order.iter().rev()
    }

    fn evict(&mut self) {
        let keep = usize::from(self.options.keep_newest);
        while self.total > self.options.budget && self.order.len() > keep {
            let Some((_, entry)) = self.order.pop_lru() else {
                break;
            };
            self.total -= entry.bytes;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use jiff::ZonedDateTime;

    use super::*;
    use crate::clock::SystemClock;

    /// Time that only a test moves.
    struct Manual(Mutex<Instant>);

    impl Clock for Manual {
        fn now(&self) -> ZonedDateTime {
            unreachable!("the cache reads no wall time")
        }

        fn instant(&self) -> Instant {
            *self.0.lock().unwrap()
        }
    }

    struct Meta {
        conn: &'static str,
        label: &'static str,
    }

    const NONE: Meta = Meta {
        conn: "",
        label: "",
    };

    type Cache = ByteLru<&'static str, &'static str, Meta>;

    fn clock() -> Arc<Manual> {
        Arc::new(Manual(Mutex::new(SystemClock.instant())))
    }

    fn cache(budget: u64, options: Options<&'static str, Meta>) -> Cache {
        ByteLru::new(Options { budget, ..options }, clock())
    }

    fn set(cache: &mut Cache, key: &'static str, bytes: u64) -> bool {
        cache.set(key, key, bytes, NONE)
    }

    #[test]
    fn evicts_oldest_once_budget_exceeded() {
        let mut l = cache(100, Options::default());
        for key in ["a", "b", "c"] {
            set(&mut l, key, 40);
        }
        assert!(l.bytes() <= 100);
        assert!(l.get(&"a").is_none());
        assert_eq!(l.get(&"b"), Some(&"b"));
        assert_eq!(l.get(&"c"), Some(&"c"));
    }

    #[test]
    fn get_touches_entry() {
        let mut l = cache(100, Options::default());
        set(&mut l, "a", 40);
        set(&mut l, "b", 40);
        l.get(&"a");
        set(&mut l, "c", 40);
        assert!(l.get(&"a").is_some());
        assert!(l.get(&"b").is_none());
    }

    #[test]
    fn max_share_refuses_and_evicts_nothing() {
        let refused = Arc::new(Mutex::new(String::new()));
        let seen = refused.clone();
        let mut l = cache(
            100,
            Options {
                max_share: 2,
                on_refuse: Some(Box::new(move |key, bytes, budget, meta: &Meta| {
                    assert_eq!((bytes, budget), (51, 100));
                    *seen.lock().unwrap() = format!("{key}:{}", meta.label);
                })),
                ..Options::default()
            },
        );
        set(&mut l, "small", 40);
        let huge = Meta {
            conn: "",
            label: "huge",
        };
        assert!(!l.set("huge", "h", 51, huge));
        assert!(l.get(&"huge").is_none());
        assert_eq!((l.len(), l.bytes()), (1, 40));
        assert_eq!(*refused.lock().unwrap(), "huge:huge");
    }

    #[test]
    fn max_share_one_refuses_only_over_whole_budget() {
        let mut l = cache(
            100,
            Options {
                max_share: 1,
                ..Options::default()
            },
        );
        set(&mut l, "a", 60);
        assert!(!set(&mut l, "big", 101));
        assert!(l.get(&"a").is_some());
        assert!(set(&mut l, "full", 100));
        assert!(l.get(&"a").is_none());
    }

    #[test]
    fn keep_newest_keeps_lone_oversized_entry() {
        let mut l = cache(
            100,
            Options {
                keep_newest: true,
                ..Options::default()
            },
        );
        set(&mut l, "a", 40);
        set(&mut l, "big", 150);
        assert!(l.get(&"a").is_none());
        assert!(l.get(&"big").is_some());
        assert_eq!(l.len(), 1);
        set(&mut l, "c", 10);
        assert!(l.get(&"big").is_none());
    }

    #[test]
    fn delete_where_removes_matching_entries() {
        let mut l = cache(1000, Options::default());
        for (key, conn) in [("a", "conn1"), ("b", "conn2")] {
            l.set(key, key, 10, Meta { conn, label: "" });
        }
        assert_eq!(l.delete_where(|meta| meta.conn == "conn1"), 1);
        assert_eq!((l.len(), l.bytes()), (1, 10));
        assert!(l.get(&"a").is_none());
    }

    #[test]
    fn update_keeps_position_and_timestamp() {
        let time = clock();
        let mut l: Cache = ByteLru::new(
            Options {
                budget: 100,
                ..Options::default()
            },
            time.clone(),
        );
        set(&mut l, "a", 40);
        let at = *time.0.lock().unwrap();
        *time.0.lock().unwrap() += std::time::Duration::from_millis(2);
        set(&mut l, "b", 40);
        assert!(l.update(&"a", "a-updated", 40));
        let (key, entry) = l.entries().next().unwrap();
        assert_eq!((*key, entry.value, entry.at), ("a", "a-updated", at));
        set(&mut l, "c", 40);
        assert!(l.get(&"a").is_none());
        assert!(!l.update(&"missing", "x", 10));
    }

    #[test]
    fn set_budget_shrinks_immediately() {
        let mut l = cache(1000, Options::default());
        set(&mut l, "a", 400);
        set(&mut l, "b", 400);
        l.set_budget(500);
        assert!(l.bytes() <= 500);
        assert!(l.get(&"a").is_none());
        assert!(l.get(&"b").is_some());
    }
}
