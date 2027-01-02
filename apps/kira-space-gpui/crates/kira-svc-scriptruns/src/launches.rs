//! One-use launch tokens: a terminal tab sends one back to begin what a call prepared. A token
//! works once, within [`TTL`], and only for what it was made for. Tokens are never logged.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use jiff::Timestamp;
use kira_base::sync::lock;
use kira_base::token;

use crate::error::RunError;
use crate::seams::WallTimer;

pub const TTL: Duration = Duration::from_secs(60);

/// What a token may be used for.
#[derive(Clone, PartialEq, Eq)]
pub enum Bound {
    Script(String),
    Command(String),
}

struct Held<T> {
    bound: Bound,
    since: Timestamp,
    /// Dropped when the token is refused or expires, which releases what it holds.
    value: T,
}

/// Values can carry secrets, so this has no `Debug`.
pub struct Launches<T> {
    timer: Arc<dyn WallTimer>,
    held: Mutex<HashMap<String, Held<T>>>,
}

impl<T> Launches<T> {
    pub fn new(timer: Arc<dyn WallTimer>) -> Self {
        Self {
            timer,
            held: Mutex::default(),
        }
    }

    /// Keeps `value` under a new token.
    pub fn put(&self, bound: Bound, value: T) -> Result<String, RunError> {
        let (secret, _) = token::mint().map_err(|error| RunError::internal(error.to_string()))?;
        let text = secret.reveal().to_owned();
        self.sweep();
        let since = self.timer.now().timestamp();
        let held = Held {
            bound,
            since,
            value,
        };
        lock(&self.held).insert(text.clone(), held);
        Ok(text)
    }

    /// Takes the value of a token. Any use spends it, a refused one too.
    pub fn take(&self, token: &str, bound: &Bound) -> Option<T> {
        let held = lock(&self.held).remove(token)?;
        let fresh = !expired(held.since, self.timer.now().timestamp());
        (fresh && held.bound == *bound).then_some(held.value)
    }

    /// Drops the expired values, and with them their secrets and files.
    pub fn sweep(&self) {
        let now = self.timer.now().timestamp();
        let gone: Vec<Held<T>> = {
            let mut held = lock(&self.held);
            let old: Vec<String> = held
                .iter()
                .filter(|(_, one)| expired(one.since, now))
                .map(|(token, _)| token.clone())
                .collect();
            old.iter().filter_map(|token| held.remove(token)).collect()
        };
        // A release may touch the disk, so it runs without the lock.
        drop(gone);
    }

    /// Drops every value, at a quit.
    pub fn clear(&self) {
        let gone = std::mem::take(&mut *lock(&self.held));
        drop(gone);
    }
}

fn expired(since: Timestamp, now: Timestamp) -> bool {
    now.duration_since(since).unsigned_abs() > TTL
}
