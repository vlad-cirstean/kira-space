//! View state of surfaces that are not on screen: it survives a module or tab switch, never a
//! restart. The least recently used keys go first.

use std::collections::{HashMap, VecDeque};

use gpui::Global;
use kira_wire::Json;
use serde::Serialize;
use serde::de::DeserializeOwned;

/// Entries kept before the oldest goes.
pub const VIEW_STATE_MAX: usize = 400;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Scroll {
    pub top: f32,
    pub left: f32,
}

/// The key of one surface of a tab.
pub fn tab_view_key(tab_id: &str, surface: &str) -> String {
    format!("tab:{tab_id}:{surface}")
}

#[derive(Default)]
pub struct KeptState {
    values: HashMap<String, Json>,
    scrolls: HashMap<String, Scroll>,
    /// Oldest first.
    order: VecDeque<String>,
}

impl Global for KeptState {}

impl KeptState {
    pub fn read<T: DeserializeOwned>(&self, key: &str) -> Option<T> {
        serde_json::from_value(self.values.get(key)?.clone()).ok()
    }

    pub fn write<T: Serialize>(&mut self, key: &str, value: &T) {
        if let Ok(value) = serde_json::to_value(value) {
            self.values.insert(key.to_owned(), value);
            self.touch(key);
        }
    }

    pub fn scroll(&self, key: &str) -> Option<Scroll> {
        self.scrolls.get(key).copied()
    }

    pub fn set_scroll(&mut self, key: &str, scroll: Scroll) {
        self.scrolls.insert(key.to_owned(), scroll);
        self.touch(key);
    }

    /// Forgets every key that starts with `prefix`, as a closed tab does.
    pub fn drop_prefix(&mut self, prefix: &str) {
        self.values.retain(|key, _| !key.starts_with(prefix));
        self.scrolls.retain(|key, _| !key.starts_with(prefix));
        self.order.retain(|key| !key.starts_with(prefix));
    }

    fn touch(&mut self, key: &str) {
        self.order.retain(|k| k != key);
        self.order.push_back(key.to_owned());
        while self.order.len() > VIEW_STATE_MAX {
            if let Some(oldest) = self.order.pop_front() {
                self.values.remove(&oldest);
                self.scrolls.remove(&oldest);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{KeptState, Scroll, VIEW_STATE_MAX, tab_view_key};

    #[test]
    fn the_least_recently_used_key_goes_first() {
        let mut state = KeptState::default();
        for i in 0..VIEW_STATE_MAX {
            state.write(&format!("k{i}"), &i);
        }
        // Reading does not renew; a write does.
        state.write("k0", &0);
        state.write("new", &1);
        assert_eq!(state.read::<usize>("k0"), Some(0));
        assert_eq!(state.read::<usize>("k1"), None);
        assert_eq!(state.read::<usize>("new"), Some(1));
    }

    #[test]
    fn a_closed_tab_drops_its_keys() {
        let mut state = KeptState::default();
        state.write(&tab_view_key("t1", "filter"), &"x");
        state.set_scroll(
            &tab_view_key("t1", "list"),
            Scroll {
                top: 4.0,
                left: 0.0,
            },
        );
        state.write(&tab_view_key("t2", "filter"), &"y");
        state.drop_prefix(&tab_view_key("t1", ""));
        assert_eq!(state.read::<String>("tab:t1:filter"), None);
        assert_eq!(state.scroll("tab:t1:list"), None);
        assert_eq!(state.read::<String>("tab:t2:filter").as_deref(), Some("y"));
    }
}
