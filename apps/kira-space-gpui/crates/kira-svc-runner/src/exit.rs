//! How a run or a terminal on a runner ended.

use kira_runner_client::Error;
use kira_runner_proto::payload::ExitPayload;

/// The exit code of a child that a signal ended.
pub const SIGNALLED: i32 = -1;

#[derive(Debug)]
pub enum Outcome {
    /// The child's own exit record.
    Exited(ExitPayload),
    /// The client closed: the child keeps running.
    Detached,
    /// The runner answered that it cannot give this session.
    Gone(Error),
    /// No usable exit: the record was lost, or the stream ended without one.
    Broken(Option<Error>),
}

/// `error` is what the session ended with, `exit` the exit record it applied.
pub fn outcome(error: Option<Error>, exit: Option<ExitPayload>) -> Outcome {
    match (error, exit) {
        (None, Some(exit)) if !exit.lost => Outcome::Exited(exit),
        (Some(Error::Closed), _) => Outcome::Detached,
        (Some(error @ Error::Runner(_)), _) => Outcome::Gone(error),
        (error, _) => Outcome::Broken(error),
    }
}

pub fn code(exit: &ExitPayload) -> i32 {
    if exit.signal != 0 {
        return SIGNALLED;
    }
    i32::try_from(exit.code).unwrap_or(SIGNALLED)
}
