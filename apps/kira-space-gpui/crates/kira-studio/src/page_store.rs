//! The page each tab shows, kept outside its view.

use std::collections::HashMap;

/// The result page of each tab. `P` is the decoded page of one view kind.
#[derive(Debug)]
pub struct PageStore<P> {
    pages: HashMap<String, P>,
}

impl<P> Default for PageStore<P> {
    fn default() -> Self {
        Self {
            pages: HashMap::new(),
        }
    }
}

impl<P> PageStore<P> {
    pub fn get(&self, tab_id: &str) -> Option<&P> {
        self.pages.get(tab_id)
    }

    pub fn set(&mut self, tab_id: impl Into<String>, page: P) {
        self.pages.insert(tab_id.into(), page);
    }

    pub fn remove(&mut self, tab_id: &str) -> Option<P> {
        self.pages.remove(tab_id)
    }
}
