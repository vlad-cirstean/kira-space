//! May this host's container stop? Every daemon in it is asked, and one that cannot say is never
//! taken for idle: Stop, Recreate and Remove must not end agents they cannot see.

use kira_runner_proto::message::SessionInfo;

use crate::container::live_versions;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Idle,
    Busy,
    /// Could not be asked, or answered in part.
    Silent,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    SessionsLive,
    RunnerSilent,
}

/// A container that does not run holds no session.
pub fn not_running() -> Answer {
    Answer::Idle
}

/// The answer of this app's own daemon over its link; `None` when it could not be asked.
pub fn sessions(list: Option<&[SessionInfo]>) -> Answer {
    match list {
        Some(list) if list.iter().any(|session| session.running) => Answer::Busy,
        Some(_) => Answer::Idle,
        None => Answer::Silent,
    }
}

/// The answer of every daemon through `kira-runner list`. It fails when one daemon does not
/// answer, and that daemon may hold agents.
pub fn listed(succeeded: bool, stdout: &str) -> Answer {
    if !live_versions(stdout).is_empty() {
        Answer::Busy
    } else if succeeded {
        Answer::Idle
    } else {
        Answer::Silent
    }
}

/// Idle only when something was asked and all of it was idle.
pub fn verdict(answers: impl IntoIterator<Item = Answer>) -> Answer {
    let mut out = None;
    for answer in answers {
        out = Some(match (out, answer) {
            (Some(Answer::Busy), _) | (_, Answer::Busy) => Answer::Busy,
            (Some(Answer::Silent), _) | (_, Answer::Silent) => Answer::Silent,
            _ => Answer::Idle,
        });
    }
    out.unwrap_or(Answer::Silent)
}

pub fn refusal(answer: Answer) -> Option<Refusal> {
    match answer {
        Answer::Idle => None,
        Answer::Busy => Some(Refusal::SessionsLive),
        Answer::Silent => Some(Refusal::RunnerSilent),
    }
}
