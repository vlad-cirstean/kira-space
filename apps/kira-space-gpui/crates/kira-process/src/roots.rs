//! Process trees Kira started, which the metrics sampler follows. A reaped but untracked root's
//! reused pid can count an outside process for one sample.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

use rustix::process::Pid;

/// Agent CLI trees.
pub static AGENTS: LazyLock<Roots> = LazyLock::new(Roots::default);
/// User script trees: script runs, pre-connect scripts.
pub static SCRIPTS: LazyLock<Roots> = LazyLock::new(Roots::default);

#[derive(Default)]
pub struct Roots(Mutex<HashMap<Pid, usize>>);

impl Roots {
    /// Counts `pid` as a root until the returned value is dropped.
    pub fn track(&self, pid: Pid) -> Tracked<'_> {
        *self.lock().entry(pid).or_default() += 1;
        Tracked { roots: self, pid }
    }

    /// The tracked pids, in no order.
    pub fn pids(&self) -> Vec<Pid> {
        self.lock().keys().copied().collect()
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<Pid, usize>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

pub struct Tracked<'a> {
    roots: &'a Roots,
    pid: Pid,
}

impl Drop for Tracked<'_> {
    fn drop(&mut self) {
        let mut counts = self.roots.lock();
        match counts.get_mut(&self.pid) {
            Some(count) if *count > 1 => *count -= 1,
            _ => {
                counts.remove(&self.pid);
            }
        }
    }
}
