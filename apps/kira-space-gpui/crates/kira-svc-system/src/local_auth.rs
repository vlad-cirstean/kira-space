//! The gate in front of a saved secret: the system asks the person, and one answer holds for a
//! while.

use std::fmt;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use kira_base::clock::Clock;
use kira_base::sync::lock;
use kira_os::auth::Answer;

/// How long a grant holds. It does not slide, so no session keeps one authentication open.
pub const GRACE: Duration = Duration::from_mins(5);

/// The person paces the sheet; this only keeps a wedged call from hanging.
pub const PROMPT_LIMIT: Duration = Duration::from_secs(120);

/// What the system offers; [`System`] in the app.
pub trait OsAuth: Send + Sync {
    fn available(&self) -> bool;
    /// Blocks while the system asks.
    fn evaluate(&self, reason: &str) -> Answer;
}

pub struct System;

impl OsAuth for System {
    fn available(&self) -> bool {
        kira_os::auth::available()
    }

    fn evaluate(&self, reason: &str) -> Answer {
        kira_os::auth::evaluate(reason, PROMPT_LIMIT)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Granted,
    Cancelled,
    /// The system cannot ask: the app asks for a confirmation of its own.
    Unavailable,
}

#[derive(Debug, PartialEq, Eq)]
pub struct TimedOut;

impl fmt::Display for TimedOut {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("localauth: the local authentication prompt did not answer within the timeout")
    }
}

impl std::error::Error for TimedOut {}

pub struct Authorizer {
    clock: Arc<dyn Clock>,
    system: Arc<dyn OsAuth>,
    /// One sheet at a time: a second request waits, then uses the grant.
    prompt: Mutex<()>,
    grant: Mutex<Option<Grant>>,
}

/// Both ends must lie ahead: the monotonic clock can stop while the machine sleeps, and the wall
/// clock can be set back.
#[derive(Clone, Copy)]
struct Grant {
    instant: Instant,
    seconds: i64,
}

impl Authorizer {
    pub fn new(clock: Arc<dyn Clock>, system: Arc<dyn OsAuth>) -> Self {
        if system.available() {
            tracing::info!(scope = "localauth", "local authentication available");
        } else {
            tracing::warn!(
                scope = "localauth",
                "local authentication unavailable, reveals fall back to an in-app confirmation"
            );
        }
        Self {
            clock,
            system,
            prompt: Mutex::new(()),
            grant: Mutex::new(None),
        }
    }

    /// Blocks while the system asks, so call it off the main thread. `confirmed` counts only where
    /// the system cannot ask, so that a caller cannot skip the sheet by claiming it; such a grant
    /// holds for this one call.
    pub fn authorize(&self, reason: &str, confirmed: bool) -> Result<Outcome, TimedOut> {
        if self.granted() {
            return Ok(Outcome::Granted);
        }
        let without_system = if confirmed {
            Outcome::Granted
        } else {
            Outcome::Unavailable
        };
        if !self.system.available() {
            return Ok(without_system);
        }
        let _one = lock(&self.prompt);
        if self.granted() {
            return Ok(Outcome::Granted);
        }
        match self.system.evaluate(reason) {
            Answer::Granted => {
                let grace = GRACE.as_secs().cast_signed();
                *lock(&self.grant) = Some(Grant {
                    instant: self.clock.instant() + GRACE,
                    seconds: self.clock.now().timestamp().as_second() + grace,
                });
                Ok(Outcome::Granted)
            }
            Answer::Cancelled => Ok(Outcome::Cancelled),
            Answer::Unavailable => Ok(without_system),
            Answer::TimedOut => Err(TimedOut),
        }
    }

    fn granted(&self) -> bool {
        lock(&self.grant).is_some_and(|grant| {
            self.clock.instant() < grant.instant
                && self.clock.now().timestamp().as_second() < grant.seconds
        })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU32, Ordering};

    use jiff::ZonedDateTime;
    use kira_base::clock::SystemClock;

    use super::*;

    struct Time {
        origin: Instant,
        /// Passed on the monotonic and on the wall clock.
        passed: Mutex<(Duration, i64)>,
    }

    impl Time {
        fn new() -> Arc<Self> {
            Arc::new(Self {
                origin: SystemClock.instant(),
                passed: Mutex::new((Duration::ZERO, 0)),
            })
        }

        fn advance(&self, monotonic: Duration, wall: i64) {
            let mut passed = lock(&self.passed);
            passed.0 += monotonic;
            passed.1 += wall;
        }
    }

    impl Clock for Time {
        fn now(&self) -> ZonedDateTime {
            let second = 1_000_000 + lock(&self.passed).1;
            let stamp = jiff::Timestamp::from_second(second).expect("time");
            ZonedDateTime::new(stamp, jiff::tz::TimeZone::UTC)
        }

        fn instant(&self) -> Instant {
            self.origin + lock(&self.passed).0
        }
    }

    struct Fake {
        available: bool,
        answer: Answer,
        asked: AtomicU32,
        slow: Duration,
    }

    impl Fake {
        fn new(available: bool, answer: Answer) -> Arc<Self> {
            Arc::new(Self {
                available,
                answer,
                asked: AtomicU32::new(0),
                slow: Duration::ZERO,
            })
        }

        fn asked(&self) -> u32 {
            self.asked.load(Ordering::SeqCst)
        }
    }

    impl OsAuth for Fake {
        fn available(&self) -> bool {
            self.available
        }

        fn evaluate(&self, _: &str) -> Answer {
            self.asked.fetch_add(1, Ordering::SeqCst);
            std::thread::sleep(self.slow);
            self.answer
        }
    }

    fn gate(system: &Arc<Fake>) -> (Authorizer, Arc<Time>) {
        let time = Time::new();
        (Authorizer::new(time.clone(), system.clone()), time)
    }

    fn ask(gate: &Authorizer, confirmed: bool) -> Result<Outcome, TimedOut> {
        gate.authorize("reveal a saved connection password.", confirmed)
    }

    #[test]
    fn a_grant_holds_for_five_minutes_without_sliding() {
        let system = Fake::new(true, Answer::Granted);
        let (gate, time) = gate(&system);
        assert_eq!(ask(&gate, false), Ok(Outcome::Granted));
        time.advance(Duration::from_mins(4), 240);
        assert_eq!(ask(&gate, false), Ok(Outcome::Granted));
        assert_eq!(system.asked(), 1);
        time.advance(Duration::from_mins(1), 60);
        assert_eq!(ask(&gate, false), Ok(Outcome::Granted));
        assert_eq!(system.asked(), 2);
    }

    #[test]
    fn either_clock_past_the_end_asks_again() {
        let system = Fake::new(true, Answer::Granted);
        let (gate, time) = gate(&system);
        ask(&gate, false).expect("grant");
        // Asleep: only the wall clock moved.
        time.advance(Duration::ZERO, 301);
        ask(&gate, false).expect("grant");
        // The wall clock set back: only the monotonic one moved.
        time.advance(GRACE, -600);
        ask(&gate, false).expect("grant");
        assert_eq!(system.asked(), 3);
    }

    #[test]
    fn a_refusal_or_a_timeout_records_no_grant() {
        for (answer, want) in [
            (Answer::Cancelled, Ok(Outcome::Cancelled)),
            (Answer::TimedOut, Err(TimedOut)),
        ] {
            let system = Fake::new(true, answer);
            let (gate, _) = gate(&system);
            assert_eq!(ask(&gate, true), want, "confirmed must not skip the sheet");
            assert_eq!(ask(&gate, false), want);
            assert_eq!(system.asked(), 2);
        }
    }

    #[test]
    fn a_confirmation_counts_once_where_the_system_cannot_ask() {
        // No sheet at all, and a system that refuses the one asked for.
        for (available, asked) in [(false, 0), (true, 2)] {
            let system = Fake::new(available, Answer::Unavailable);
            let (gate, _) = gate(&system);
            assert_eq!(ask(&gate, true), Ok(Outcome::Granted));
            assert_eq!(ask(&gate, false), Ok(Outcome::Unavailable));
            assert_eq!(system.asked(), asked);
        }
    }

    #[test]
    fn racing_requests_ask_once() {
        let system = Arc::new(Fake {
            available: true,
            answer: Answer::Granted,
            asked: AtomicU32::new(0),
            slow: Duration::from_millis(50),
        });
        let (gate, _) = gate(&system);
        std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| assert_eq!(ask(&gate, false), Ok(Outcome::Granted)));
            }
        });
        assert_eq!(system.asked(), 1);
    }
}
