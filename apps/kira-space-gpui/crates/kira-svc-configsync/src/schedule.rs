//! When the next background fetch runs.

use std::time::Duration;

use backon::{BackoffBuilder as _, ExponentialBackoff, ExponentialBuilder};

const BACKOFF_CAP: Duration = Duration::from_secs(60 * 60);
const FACTOR: f32 = 1.5;

/// How one background fetch ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Ok,
    /// Worth trying again: the waits grow.
    Transient,
    /// Stops the schedule until a fetch a person asks for succeeds.
    Permanent,
}

#[derive(Default)]
pub struct Schedule {
    backoff: Option<ExponentialBackoff>,
}

impl Schedule {
    /// Forgets the failures.
    pub fn reset(&mut self) {
        self.backoff = None;
    }

    /// The wait before the next background fetch, none to stop. `minutes` is the interval as the
    /// settings say it now; 0 or less is off.
    pub fn after(&mut self, minutes: i64, outcome: Outcome) -> Option<Duration> {
        let interval = Duration::from_secs(u64::try_from(minutes).ok()?.checked_mul(60)?);
        if interval.is_zero() {
            return None;
        }
        match outcome {
            Outcome::Ok => {
                self.reset();
                Some(interval)
            }
            Outcome::Transient => self
                .backoff
                .get_or_insert_with(|| {
                    ExponentialBuilder::new()
                        .with_min_delay(interval)
                        .with_factor(FACTOR)
                        .with_max_delay(interval.max(BACKOFF_CAP))
                        .without_max_times()
                        .build()
                })
                .next(),
            Outcome::Permanent => None,
        }
    }
}
