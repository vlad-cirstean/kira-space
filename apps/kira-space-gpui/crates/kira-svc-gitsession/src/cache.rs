//! One cached value of a repository.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use kira_base::sync::lock;

struct Held<T> {
    generation: u64,
    at: Instant,
    value: T,
}

/// The value read last. It is served only in the generation it was read in, and for `life` when one
/// is set.
pub(crate) struct Slot<T> {
    life: Option<Duration>,
    held: Mutex<Option<Held<T>>>,
}

impl<T: Clone> Slot<T> {
    pub(crate) fn new(life: Option<Duration>) -> Self {
        Self {
            life,
            held: Mutex::new(None),
        }
    }

    pub(crate) fn get(&self, generation: u64, now: Instant) -> Option<T> {
        let held = lock(&self.held);
        let held = held.as_ref()?;
        let fresh = self
            .life
            .is_none_or(|life| now.saturating_duration_since(held.at) < life);
        (held.generation == generation && fresh).then(|| held.value.clone())
    }

    /// `generation` is the one taken before the read, so a change during it is not overwritten.
    pub(crate) fn set(&self, generation: u64, now: Instant, value: T) {
        *lock(&self.held) = Some(Held {
            generation,
            at: now,
            value,
        });
    }
}
