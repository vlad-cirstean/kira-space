//! Pages of a graph walk into a commit store. A walk that starts over is collected aside and
//! swapped in whole, so the shown rows never shrink mid-walk.

use std::sync::Arc;

use crate::store::{ChunkError, CommitStore, PackedChunk};

/// What a page says about the walk.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Walk {
    pub remaining: i64,
    pub exhausted: bool,
    pub source: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Applied {
    /// The shown store grew. `reset` says it was emptied first.
    Live { reset: bool },
    /// Collected aside; `ready` once it may be swapped in.
    Staged { ready: bool },
    /// The page did not fit: walk again from row 0.
    Corrupted,
    /// A second bad page in a row: give up.
    Unrecoverable,
}

struct Staging {
    store: CommitStore,
    /// Rows the shown store had: the swap waits for as many.
    target: u32,
    ready: bool,
    walk: Option<Walk>,
}

#[derive(Default)]
pub struct PackedStream {
    /// Shared with a rebuild in flight; an append then writes to a copy.
    store: Arc<CommitStore>,
    walk: Walk,
    /// Grows each time the store's rows are replaced.
    generation: u64,
    corruptions: u32,
    staging: Option<Staging>,
    /// A restart empties the shown rows at once.
    in_place: bool,
}

impl PackedStream {
    /// For a list that may show a restarted walk as it arrives.
    pub fn in_place() -> Self {
        Self {
            in_place: true,
            ..Self::default()
        }
    }

    pub fn store(&self) -> &CommitStore {
        &self.store
    }

    pub fn snapshot(&self) -> Arc<CommitStore> {
        self.store.clone()
    }

    pub fn walk(&self) -> &Walk {
        &self.walk
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// The collected store, once it may be swapped in.
    pub fn pending(&self) -> Option<&CommitStore> {
        self.staging.as_ref().filter(|s| s.ready).map(|s| &s.store)
    }

    /// The walk ended: what was collected is complete. False when nothing was.
    pub fn finish_staging(&mut self) -> bool {
        match &mut self.staging {
            Some(staging) => {
                staging.ready = true;
                true
            }
            None => false,
        }
    }

    pub fn discard_staging(&mut self) {
        self.staging = None;
    }

    /// Swaps the ready collected store in.
    pub fn commit_staged(&mut self) -> bool {
        let Some(staging) = self.staging.take_if(|s| s.ready) else {
            return false;
        };
        self.store = Arc::new(staging.store);
        if let Some(walk) = staging.walk {
            self.walk = walk;
        }
        self.generation += 1;
        true
    }

    pub fn reset(&mut self) {
        self.corruptions = 0;
        self.staging = None;
        self.clear();
    }

    fn clear(&mut self) {
        self.store = Arc::default();
        self.walk = Walk::default();
        self.generation += 1;
    }

    pub fn apply(&mut self, walk: Walk, rows: Option<&PackedChunk>) -> Applied {
        let mut reset = false;
        let restart = rows.is_some_and(|rows| rows.from == 0) && !self.store.is_empty();
        if restart && self.in_place {
            self.clear();
            reset = true;
        } else if restart {
            self.staging = Some(Staging {
                store: CommitStore::default(),
                target: self.store.len(),
                ready: false,
                walk: None,
            });
            reset = true;
        }
        let into = match &mut self.staging {
            Some(staging) => &mut staging.store,
            None => Arc::make_mut(&mut self.store),
        };
        if let Some(rows) = rows {
            let appended: Result<_, ChunkError> = into.append_packed(rows);
            if appended.is_err() {
                self.staging = None;
                self.corruptions += 1;
                return if self.corruptions > 1 {
                    Applied::Unrecoverable
                } else {
                    Applied::Corrupted
                };
            }
        }
        self.corruptions = 0;
        if let Some(staging) = &mut self.staging {
            staging.ready |= staging.store.len() >= staging.target || walk.exhausted;
            staging.walk = Some(walk);
            return Applied::Staged {
                ready: staging.ready,
            };
        }
        self.walk = walk;
        Applied::Live { reset }
    }

    pub fn apply_status(&mut self, remaining: i64, exhausted: bool) {
        self.walk.remaining = remaining;
        self.walk.exhausted = exhausted;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(from: u32, to: u32) -> PackedChunk {
        let count = (to - from) as usize;
        PackedChunk {
            from,
            to,
            sha_width: 20,
            shas: (from..to).flat_map(|n| [n as u8 + 1; 20]).collect(),
            parent_offsets: vec![0; count + 1],
            identity_ids: vec![0; count * 4],
            times: vec![0; count * 2],
            subject_offsets: vec![0; count + 1],
            dictionary_base: u32::from(from > 0),
            dictionary: if from == 0 { vec!["a".into()] } else { vec![] },
            ..PackedChunk::default()
        }
    }

    fn walk(exhausted: bool) -> Walk {
        Walk {
            exhausted,
            ..Walk::default()
        }
    }

    #[test]
    fn a_new_walk_is_swapped_in_once_it_covers_the_shown_rows() {
        let mut stream = PackedStream::default();
        stream.apply(walk(false), Some(&rows(0, 2)));
        stream.apply(walk(false), Some(&rows(2, 3)));
        assert_eq!(
            stream.apply(walk(false), Some(&rows(0, 2))),
            Applied::Staged { ready: false }
        );
        assert_eq!(stream.store().len(), 3);
        assert!(!stream.commit_staged());
        assert_eq!(
            stream.apply(walk(false), Some(&rows(2, 3))),
            Applied::Staged { ready: true }
        );
        let generation = stream.generation();
        assert!(stream.commit_staged());
        assert_eq!(stream.generation(), generation + 1);
    }

    #[test]
    fn a_second_bad_page_in_a_row_gives_up() {
        let mut stream = PackedStream::default();
        assert_eq!(
            stream.apply(walk(false), Some(&rows(5, 6))),
            Applied::Corrupted
        );
        assert_eq!(
            stream.apply(walk(false), Some(&rows(5, 6))),
            Applied::Unrecoverable
        );
    }
}
