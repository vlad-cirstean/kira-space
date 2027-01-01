//! The newest records of a session in memory: what live attach streams are served from.

use std::collections::VecDeque;
use std::sync::Arc;

use kira_runner_journal::{Kind, Record};

/// What a record costs beside its payload.
const OVERHEAD: usize = 16;

pub(crate) struct Tail {
    records: VecDeque<Arc<Record>>,
    size: usize,
    limit: usize,
}

impl Tail {
    pub(crate) fn new(limit: usize) -> Self {
        Self {
            records: VecDeque::new(),
            size: 0,
            limit,
        }
    }

    /// Adds the record that follows number `last`. A jump means the journal wrote a gap record the
    /// tail never saw, so it restarts and streams behind it replay from disk.
    pub(crate) fn push(&mut self, record: Record, last: u64) {
        if record.seq != last + 1 {
            self.records.clear();
            self.size = 0;
        }
        self.size += record.payload.len() + OVERHEAD;
        self.records.push_back(Arc::new(record));
        while self.size > self.limit && self.records.len() > 1 {
            if let Some(old) = self.records.pop_front() {
                self.size -= old.payload.len() + OVERHEAD;
            }
        }
    }

    /// Up to `max` records numbered `next` to `durable`, or none when the tail no longer reaches
    /// back to `next`.
    pub(crate) fn from(&self, next: u64, durable: u64, max: usize) -> Vec<Arc<Record>> {
        if self.records.front().is_none_or(|first| next < first.seq) {
            return Vec::new();
        }
        let start = self.records.partition_point(|record| record.seq < next);
        self.records
            .range(start..)
            .take_while(|record| record.seq <= durable)
            .take(max)
            .cloned()
            .collect()
    }

    /// The number of the oldest output record held: where a retention-gapped stream repaints from.
    pub(crate) fn oldest_output(&self) -> Option<u64> {
        self.records
            .iter()
            .find(|record| record.kind == Kind::Output)
            .map(|record| record.seq)
    }
}
