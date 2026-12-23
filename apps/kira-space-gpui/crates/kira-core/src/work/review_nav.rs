//! Cross-file review navigation: the review list registers by code repo id; diff tabs ask it for
//! the adjacent file.

use std::collections::BTreeMap;
use std::rc::Rc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Next,
    Previous,
}

pub trait ReviewNavigator {
    fn adjacent_file(&self, path: &str, dir: Direction) -> Option<String>;
    fn select_file(&self, path: &str);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Landing {
    First,
    Last,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Arrival {
    pub repo_id: String,
    pub path: String,
    pub at: Landing,
}

#[derive(Default)]
pub struct ReviewNavigation {
    navigators: BTreeMap<String, (u64, Rc<dyn ReviewNavigator>)>,
    next: u64,
    arrival: Option<Arrival>,
}

impl ReviewNavigation {
    /// Returns the token for [`ReviewNavigation::unregister`]; a later registration for the same
    /// repo is not removed by an older token.
    pub fn register(&mut self, repo_id: &str, navigator: Rc<dyn ReviewNavigator>) -> u64 {
        self.next += 1;
        self.navigators
            .insert(repo_id.to_owned(), (self.next, navigator));
        self.next
    }

    pub fn unregister(&mut self, repo_id: &str, token: u64) {
        if self
            .navigators
            .get(repo_id)
            .is_some_and(|(t, _)| *t == token)
        {
            self.navigators.remove(repo_id);
        }
    }

    pub fn navigator_for(&self, repo_id: &str) -> Option<Rc<dyn ReviewNavigator>> {
        self.navigators.get(repo_id).map(|(_, n)| n.clone())
    }

    pub fn request_arrival(&mut self, arrival: Arrival) {
        self.arrival = Some(arrival);
    }

    /// The pending landing for this file, consumed once.
    pub fn take_arrival(&mut self, repo_id: &str, path: &str) -> Option<Landing> {
        match &self.arrival {
            Some(a) if a.repo_id == repo_id && a.path == path => self.arrival.take().map(|a| a.at),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Nav;
    impl ReviewNavigator for Nav {
        fn adjacent_file(&self, _: &str, _: Direction) -> Option<String> {
            None
        }
        fn select_file(&self, _: &str) {}
    }

    #[test]
    fn an_old_token_does_not_remove_a_newer_registration() {
        let mut nav = ReviewNavigation::default();
        let old = nav.register("r", Rc::new(Nav));
        let new = nav.register("r", Rc::new(Nav));
        nav.unregister("r", old);
        assert!(nav.navigator_for("r").is_some());
        nav.unregister("r", new);
        assert!(nav.navigator_for("r").is_none());
    }

    #[test]
    fn arrival_is_consumed_once_and_only_by_its_file() {
        let mut nav = ReviewNavigation::default();
        nav.request_arrival(Arrival {
            repo_id: "r".into(),
            path: "a".into(),
            at: Landing::Last,
        });
        assert_eq!(nav.take_arrival("r", "b"), None);
        assert_eq!(nav.take_arrival("r", "a"), Some(Landing::Last));
        assert_eq!(nav.take_arrival("r", "a"), None);
    }
}
