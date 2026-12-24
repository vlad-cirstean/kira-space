//! Cross-file review navigation: a review list registers for its window and code repo id; diff
//! tabs ask it for the adjacent file.

use std::collections::BTreeMap;
use std::rc::Rc;

use gpui::{App, Global};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Next,
    Previous,
}

pub trait ReviewNavigator {
    fn adjacent_file(&self, path: &str, dir: Direction, cx: &App) -> Option<String>;
    fn select_file(&self, path: &str, cx: &mut App);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Landing {
    First,
    Last,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Arrival {
    pub window_key: String,
    pub repo_id: String,
    pub path: String,
    pub at: Landing,
}

#[derive(Default)]
pub struct ReviewNavigation {
    navigators: BTreeMap<(String, String), (u64, Rc<dyn ReviewNavigator>)>,
    next: u64,
    arrival: Option<Arrival>,
}

impl Global for ReviewNavigation {}

fn key(window_key: &str, repo_id: &str) -> (String, String) {
    (window_key.to_owned(), repo_id.to_owned())
}

impl ReviewNavigation {
    /// Returns the token for [`ReviewNavigation::unregister`]; a later registration for the same
    /// repo is not removed by an older token.
    pub fn register(
        &mut self,
        window_key: &str,
        repo_id: &str,
        navigator: Rc<dyn ReviewNavigator>,
    ) -> u64 {
        self.next += 1;
        self.navigators
            .insert(key(window_key, repo_id), (self.next, navigator));
        self.next
    }

    pub fn unregister(&mut self, window_key: &str, repo_id: &str, token: u64) {
        let key = key(window_key, repo_id);
        if self.navigators.get(&key).is_some_and(|(t, _)| *t == token) {
            self.navigators.remove(&key);
        }
    }

    pub fn navigator_for(
        &self,
        window_key: &str,
        repo_id: &str,
    ) -> Option<Rc<dyn ReviewNavigator>> {
        let found = self.navigators.get(&key(window_key, repo_id));
        found.map(|(_, n)| n.clone())
    }

    pub fn request_arrival(&mut self, arrival: Arrival) {
        self.arrival = Some(arrival);
    }

    /// The pending landing for this file, consumed once.
    pub fn take_arrival(&mut self, window_key: &str, repo_id: &str, path: &str) -> Option<Landing> {
        let mine = self
            .arrival
            .as_ref()
            .is_some_and(|a| a.window_key == window_key && a.repo_id == repo_id && a.path == path);
        mine.then(|| self.arrival.take().map(|a| a.at)).flatten()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Nav;
    impl ReviewNavigator for Nav {
        fn adjacent_file(&self, _: &str, _: Direction, _: &App) -> Option<String> {
            None
        }
        fn select_file(&self, _: &str, _: &mut App) {}
    }

    #[test]
    fn an_old_token_does_not_remove_a_newer_registration() {
        let mut nav = ReviewNavigation::default();
        let old = nav.register("w", "r", Rc::new(Nav));
        let new = nav.register("w", "r", Rc::new(Nav));
        nav.unregister("w", "r", old);
        assert!(nav.navigator_for("w", "r").is_some());
        nav.unregister("w", "r", new);
        assert!(nav.navigator_for("w", "r").is_none());
    }

    #[test]
    fn arrival_is_consumed_once_and_only_by_its_file() {
        let mut nav = ReviewNavigation::default();
        nav.request_arrival(Arrival {
            window_key: "w".into(),
            repo_id: "r".into(),
            path: "a".into(),
            at: Landing::Last,
        });
        assert_eq!(nav.take_arrival("w", "r", "b"), None);
        assert_eq!(nav.take_arrival("x", "r", "a"), None);
        assert_eq!(nav.take_arrival("w", "r", "a"), Some(Landing::Last));
        assert_eq!(nav.take_arrival("w", "r", "a"), None);
    }
}
