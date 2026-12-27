//! The selected commit, by store row and sha.

use crate::store::CommitStore;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Selection {
    row: Option<u32>,
    sha: Option<String>,
}

impl Selection {
    pub fn row(&self) -> Option<u32> {
        self.row
    }

    pub fn sha(&self) -> Option<&str> {
        self.sha.as_deref()
    }

    pub fn select(&mut self, store: &CommitStore, row: u32) {
        if row >= store.len() {
            self.clear();
            return;
        }
        self.row = Some(row);
        self.sha = Some(store.sha(row));
    }

    /// False, with nothing selected, when the store does not hold `sha`.
    pub fn select_sha(&mut self, store: &CommitStore, sha: &str) -> bool {
        match store.row_of_sha(sha) {
            Some(row) => {
                self.row = Some(row);
                self.sha = Some(sha.to_owned());
                true
            }
            None => {
                self.clear();
                false
            }
        }
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }
}
