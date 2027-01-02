//! Small facts of a repository that rarely change: remotes, the remote's default branch, config
//! values. A write through the entry drops them; an edit made elsewhere shows within their life.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use kira_base::sync::lock;

const LIFE: Duration = Duration::from_secs(30);

#[derive(Default)]
struct Held {
    /// Raised by every drop, so a read that a write overtook is not kept.
    epoch: u64,
    values: HashMap<String, (Instant, String)>,
}

#[derive(Default)]
pub(crate) struct Meta(Mutex<Held>);

impl Meta {
    /// The fresh value of `key`, else the epoch to store a new read under.
    pub(crate) fn get(&self, key: &str, now: Instant) -> Result<String, u64> {
        let held = lock(&self.0);
        match held.values.get(key) {
            Some((at, value)) if now.saturating_duration_since(*at) < LIFE => Ok(value.clone()),
            _ => Err(held.epoch),
        }
    }

    pub(crate) fn set(&self, epoch: u64, key: String, now: Instant, value: String) {
        let mut held = lock(&self.0);
        if held.epoch == epoch {
            held.values.insert(key, (now, value));
        }
    }

    pub(crate) fn clear(&self) {
        let mut held = lock(&self.0);
        held.epoch += 1;
        held.values.clear();
    }
}
