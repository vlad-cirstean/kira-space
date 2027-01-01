//! What a run was refused: the count of each refusal and the list a run keeps of them.
//!
//! A target is a path or a host the run asked for. It goes to the UI, never to a log.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use kira_base::clock::Clock;
use kira_base::sync::lock;
use kira_messages::text::backend::SpaceAdeSandboxBlockedBody;

/// The distinct refusals a run keeps.
pub const MAX_DENIALS: usize = 50;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Denial {
    pub at: SystemTime,
    pub op: String,
    pub target: String,
    pub process: String,
    /// How often this (op, target) occurred in the run so far; 1 marks the first.
    pub count: usize,
}

impl Denial {
    pub fn new(op: &str, target: &str, process: &str) -> Self {
        Self {
            // The hub stamps it when it reports it.
            at: UNIX_EPOCH,
            op: op.to_owned(),
            target: target.to_owned(),
            process: process.to_owned(),
            count: 0,
        }
    }
}

/// Told of each refusal of one run, from the proxy's or the watcher's task; it must not block.
pub type OnDenial = Arc<dyn Fn(Denial) + Send + Sync>;

/// Counts the refusals of each watched run.
pub struct Hub {
    clock: Arc<dyn Clock>,
    runs: Mutex<HashMap<String, Watched>>,
}

struct Watched {
    on: OnDenial,
    seen: HashMap<(String, String), usize>,
}

impl Hub {
    pub fn new(clock: Arc<dyn Clock>) -> Self {
        Self {
            clock,
            runs: Mutex::default(),
        }
    }

    /// Replaces an earlier listener of the run.
    pub fn add(&self, run_id: &str, on: OnDenial) {
        let watched = Watched {
            on,
            seen: HashMap::new(),
        };
        lock(&self.runs).insert(run_id.to_owned(), watched);
    }

    pub fn remove(&self, run_id: &str) {
        lock(&self.runs).remove(run_id);
    }

    /// Whether the run is watched. Past the cap a new (op, target) counts as a repeat, so it is
    /// never kept.
    pub fn emit(&self, run_id: &str, mut denial: Denial) -> bool {
        let on = {
            let mut runs = lock(&self.runs);
            let Some(run) = runs.get_mut(run_id) else {
                return false;
            };
            let key = (denial.op.clone(), denial.target.clone());
            denial.count = if run.seen.len() < MAX_DENIALS || run.seen.contains_key(&key) {
                let count = run.seen.entry(key).or_insert(0);
                *count += 1;
                *count
            } else {
                2
            };
            Arc::clone(&run.on)
        };
        let millis = self.clock.now().timestamp().as_millisecond();
        denial.at = UNIX_EPOCH + Duration::from_millis(u64::try_from(millis).unwrap_or(0));
        on(denial);
        true
    }
}

/// One run's refusals: the first [`MAX_DENIALS`] distinct (op, target) pairs and a total.
#[derive(Default)]
pub struct Tracker {
    kept: Mutex<(Vec<Denial>, usize)>,
}

impl Tracker {
    /// Records `denial`; true when it is a new one the list keeps.
    pub fn add(&self, denial: Denial) -> bool {
        let mut kept = lock(&self.kept);
        kept.1 += 1;
        if denial.count != 1 || kept.0.len() >= MAX_DENIALS {
            return false;
        }
        kept.0.push(denial);
        true
    }

    /// The kept refusals and the total.
    pub fn snapshot(&self) -> (Vec<Denial>, usize) {
        lock(&self.kept).clone()
    }

    pub fn first(&self) -> Option<Denial> {
        lock(&self.kept).0.first().cloned()
    }

    /// `reason` behind the first refusal, unless it already names its target.
    pub fn blocked_reason(&self, reason: &str) -> String {
        let Some(first) = self.first() else {
            return reason.to_owned();
        };
        if reason.contains(&first.target) {
            return reason.to_owned();
        }
        let blocked = SpaceAdeSandboxBlockedBody {
            op: &first.op,
            target: &first.target,
        }
        .to_string();
        if reason.is_empty() {
            blocked
        } else {
            format!("{blocked} {reason}")
        }
    }
}
