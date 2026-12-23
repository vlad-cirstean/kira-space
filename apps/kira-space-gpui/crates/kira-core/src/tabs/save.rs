//! The save queue of a tab store: one save in flight, changes meanwhile join into the newest
//! snapshot, a failed snapshot stays for the next save and never retries on its own.

use crate::windows::Done;

#[derive(Default)]
pub struct Saves {
    /// The newest snapshot not yet written.
    next: Option<String>,
    last_saved: Option<String>,
    running: bool,
    waiters: Vec<Done>,
}

impl Saves {
    /// Queues `snapshot`. The first value is the future that ends once a save at or after it
    /// settled; the second is true when the caller must start the worker.
    pub fn queue(&mut self, snapshot: String) -> (Done, bool) {
        // No skip for a snapshot equal to the last saved one: it must still supersede `next`, or
        // a stale target stays.
        self.next = Some(snapshot);
        let done = Done::new();
        self.waiters.push(done.clone());
        let start = !std::mem::replace(&mut self.running, true);
        (done, start)
    }

    /// The next snapshot to write with the waiters it answers. `None` ends the worker.
    pub fn take(&mut self) -> Option<(String, Vec<Done>)> {
        match self.next.take() {
            Some(snapshot) if self.last_saved.as_ref() != Some(&snapshot) => {
                Some((snapshot, std::mem::take(&mut self.waiters)))
            }
            _ => {
                self.end();
                None
            }
        }
    }

    /// Records the result of writing `snapshot`; true when the worker goes on.
    pub fn settle(&mut self, snapshot: String, saved: bool, batch: Vec<Done>) -> bool {
        for done in batch {
            done.finish();
        }
        if saved {
            self.last_saved = Some(snapshot);
            return true;
        }
        let newer = self.next.is_some();
        if !newer {
            self.next = Some(snapshot);
            self.end();
        }
        newer
    }

    fn end(&mut self) {
        self.running = false;
        for done in std::mem::take(&mut self.waiters) {
            done.finish();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Saves;

    #[test]
    fn a_save_queued_in_flight_supersedes_and_waits() {
        let mut saves = Saves::default();
        let (first, start) = saves.queue("a".into());
        assert!(start);
        let (snapshot, batch) = saves.take().unwrap();
        assert_eq!(snapshot, "a");
        let (second, start) = saves.queue("b".into());
        assert!(!start);
        let (third, _) = saves.queue("c".into());
        assert!(saves.settle(snapshot, true, batch));
        assert!(first.is_done() && !second.is_done());
        let (snapshot, batch) = saves.take().unwrap();
        assert_eq!(snapshot, "c");
        assert!(saves.settle(snapshot, true, batch));
        assert!(second.is_done() && third.is_done());
        assert!(saves.take().is_none());
    }

    #[test]
    fn a_failed_snapshot_stays_and_retries_only_on_the_next_save() {
        let mut saves = Saves::default();
        let (done, _) = saves.queue("a".into());
        let (snapshot, batch) = saves.take().unwrap();
        assert!(!saves.settle(snapshot, false, batch));
        assert!(done.is_done());
        // The same snapshot saved again is tried again, not skipped as saved.
        let (_, start) = saves.queue("a".into());
        assert!(start);
        let (snapshot, _) = saves.take().unwrap();
        assert_eq!(snapshot, "a");
    }

    #[test]
    fn an_identical_snapshot_is_skipped_after_it_saved() {
        let mut saves = Saves::default();
        saves.queue("a".into());
        let (snapshot, batch) = saves.take().unwrap();
        saves.settle(snapshot, true, batch);
        assert!(saves.take().is_none());
        let (done, start) = saves.queue("a".into());
        assert!(start);
        assert!(saves.take().is_none());
        assert!(done.is_done());
    }
}
