//! Open windows as last reported. Plain data: the service holds the lock.

use std::collections::BTreeMap;

use kira_wire::appstorage::WindowBounds;

#[derive(Clone, Debug, Default)]
pub(crate) struct Listed {
    pub(crate) order: i64,
    /// Never restored on the next start, and never counts as the last window.
    pub(crate) ephemeral: bool,
    pub(crate) bounds: WindowBounds,
    pub(crate) focused: bool,
    pub(crate) hidden: bool,
    /// Higher means focused more recently.
    pub(crate) focus_seq: u64,
}

#[derive(Default)]
pub(crate) struct Registry {
    entries: BTreeMap<String, Listed>,
    focus_n: u64,
}

/// An ephemeral window closes and drops its row; a real one hides, keeping its row, only when no
/// other real window remains.
pub(crate) fn close_decision(ephemeral: bool, other_real: usize) -> (bool, bool) {
    if ephemeral {
        return (false, true);
    }
    (other_real == 0, other_real > 0)
}

impl Registry {
    pub(crate) fn add(&mut self, key: &str, entry: Listed) {
        self.entries.insert(key.to_owned(), entry);
    }

    pub(crate) fn remove(&mut self, key: &str) -> Option<Listed> {
        self.entries.remove(key)
    }

    pub(crate) fn get(&self, key: &str) -> Option<&Listed> {
        self.entries.get(key)
    }

    pub(crate) fn get_mut(&mut self, key: &str) -> Option<&mut Listed> {
        self.entries.get_mut(key)
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub(crate) fn keys(&self) -> Vec<String> {
        self.entries.keys().cloned().collect()
    }

    pub(crate) fn real_count(&self) -> usize {
        self.entries.values().filter(|e| !e.ephemeral).count()
    }

    pub(crate) fn others_real(&self, key: &str) -> usize {
        let own = self.get(key).is_some_and(|e| !e.ephemeral);
        self.real_count() - usize::from(own)
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = (&str, &Listed)> {
        self.entries.iter().map(|(key, e)| (key.as_str(), e))
    }

    /// The real windows in stored order, smallest key first among equals.
    pub(crate) fn real(&self) -> Vec<String> {
        let mut real: Vec<_> = self.iter().filter(|(_, e)| !e.ephemeral).collect();
        real.sort_by_key(|(key, e)| (e.order, *key));
        real.into_iter().map(|(key, _)| key.to_owned()).collect()
    }

    /// The real window with the lowest stored order, smallest key first.
    pub(crate) fn main_key(&self) -> Option<&str> {
        self.entries
            .iter()
            .filter(|(_, e)| !e.ephemeral)
            .min_by_key(|(key, e)| (e.order, key.as_str()))
            .map(|(key, _)| key.as_str())
    }

    pub(crate) fn focus(&mut self, key: &str) {
        self.focus_n += 1;
        let seq = self.focus_n;
        if let Some(entry) = self.entries.get_mut(key) {
            entry.focused = true;
            entry.hidden = false;
            entry.focus_seq = seq;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(order: i64, ephemeral: bool) -> Listed {
        Listed {
            order,
            ephemeral,
            ..Listed::default()
        }
    }

    #[test]
    fn ephemeral_windows_never_count_and_the_main_window_has_the_lowest_order() {
        let mut registry = Registry::default();
        registry.add("b", entry(1, false));
        registry.add("a", entry(1, false));
        registry.add("c", entry(0, true));
        assert_eq!(registry.real_count(), 2);
        assert_eq!(registry.main_key(), Some("a"));
        assert_eq!(registry.others_real("a"), 1);
        assert_eq!(registry.others_real("c"), 2);
        assert!(registry.remove("unknown").is_none());
        assert_eq!(registry.real_count(), 2);
    }

    #[test]
    fn only_the_last_real_window_hides() {
        assert_eq!(close_decision(true, 0), (false, true));
        assert_eq!(close_decision(false, 0), (true, false));
        assert_eq!(close_decision(false, 2), (false, true));
    }
}
