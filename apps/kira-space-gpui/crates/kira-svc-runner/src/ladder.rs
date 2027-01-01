//! The steps that stop a child on a runner. The caller takes the next step when the one before
//! did not end the session in its time.

use std::time::Duration;

use rustix::process::Signal;

/// SIGTERM's time before SIGKILL when a run names none.
pub const RUN_GRACE: Duration = Duration::from_secs(2);
/// The longest wait for a killed run's exit record.
pub const RUN_KILL_WAIT: Duration = Duration::from_secs(5);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Send the signal, then wait for the exit.
    Signal { signal: i32, wait: Duration },
    /// Close the session and leave the child to the runner.
    Detach { wait: Duration },
}

fn signal(signal: Signal, wait: Duration) -> Step {
    Step::Signal {
        signal: signal.as_raw(),
        wait,
    }
}

/// A headless run: TERM, then KILL. Running out of steps is a run that did not stop.
pub fn run_stop(grace: Duration) -> [Step; 2] {
    let grace = if grace.is_zero() { RUN_GRACE } else { grace };
    [
        signal(Signal::TERM, grace),
        signal(Signal::KILL, RUN_KILL_WAIT),
    ]
}

/// A terminal: hang-up, KILL, and a detach when the runner does not answer. With `quit_keeps`,
/// the app quits and the session is one it keeps: detach only.
pub fn terminal_stop(quit_keeps: bool, grace: Duration, kill_wait: Duration) -> Vec<Step> {
    let detach = Step::Detach { wait: kill_wait };
    if quit_keeps {
        return vec![detach];
    }
    vec![
        signal(Signal::HUP, grace),
        signal(Signal::KILL, kill_wait),
        detach,
    ]
}
