//! The end of a run as its outcome.

use kira_base::mask::Masker;
use kira_svc_agentmcp::finish::Finish;
use kira_svc_agents::headless::RunResult;
use kira_svc_agents::outcome::{
    Agent, End, Kind, Process, apply_result, first_non_empty, for_process, result_outcome,
    with_last_error,
};
use kira_svc_agents::spawn::Exit;
use kira_wire::runoutcome::{Outcome, Source, Status};

use crate::live::Cause;

const NO_REASON: &str = "the agent reported failure without a reason";

/// How a child that ran ended.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ended {
    pub code: i32,
    pub timed_out: bool,
}

impl From<&Exit> for Ended {
    fn from(exit: &Exit) -> Self {
        Self {
            code: exit.code,
            timed_out: exit.timed_out,
        }
    }
}

fn outside(cause: Cause) -> End {
    match cause {
        Cause::User => End::User,
        Cause::Quit => End::Quit,
    }
}

/// How a normal background script ended: a stop or a quit, else a failure to run, else the time
/// limit, else the exit code. `lost` is what a failed run means: it never started, or the runner
/// lost an adopted one.
pub fn headless(
    cause: Option<Cause>,
    run: Result<Ended, &str>,
    lost: End,
    timeout: &str,
    app: &str,
) -> Outcome {
    let mut process = Process {
        kind: Kind::Script,
        timeout,
        app,
        ..Process::default()
    };
    // A stop that landed before the process started makes the start fail, so the cause comes first.
    match (cause, run) {
        (Some(cause), _) => process.end = outside(cause),
        (None, Err(error)) => {
            process.end = lost;
            process.error = error;
        }
        (None, Ok(ended)) if ended.timed_out => process.end = End::Timeout,
        (None, Ok(ended)) => process.exit_code = ended.code,
    }
    for_process(process)
}

/// What is known of a smart run at its end.
#[derive(Clone, Copy, Debug, Default)]
pub struct SmartEnd<'a> {
    pub cause: Option<Cause>,
    /// The agent's finish call.
    pub finish: Option<&'a Finish>,
    /// The run resumed a conversation that no longer exists.
    pub resume_lost: bool,
    pub result: Option<&'a RunResult>,
    pub agent: Agent<'a>,
    pub ended: Ended,
    /// Why the run failed, when it did.
    pub error: Option<&'a str>,
    pub timeout: &'a str,
    pub budget_usd: f64,
    pub app: &'a str,
    pub last_error: &'a str,
}

/// How a smart run ended: the first of these that applies is the outcome. A stop, a quit, the
/// finish call, a lost resume, the closing result, a failed start, the time limit, the exit code.
pub fn smart(run: SmartEnd<'_>) -> Outcome {
    let code = run.ended.code;
    let outcome = if let Some(cause) = run.cause {
        for_process(Process {
            end: outside(cause),
            app: run.app,
            ..Process::default()
        })
    } else if let Some(finish) = run.finish {
        reported(finish, code)
    } else if run.resume_lost {
        for_process(Process {
            agent: run.agent,
            end: End::ResumeLost,
            ..Process::default()
        })
    } else if let Some(ended) = result_outcome(run.agent, run.result, code, run.budget_usd) {
        ended
    } else {
        let mut process = Process {
            agent: run.agent,
            kind: Kind::Agent,
            exit_code: code,
            timeout: run.timeout,
            ..Process::default()
        };
        if let Some(error) = run.error {
            process.end = End::StartError;
            process.error = error;
        } else if run.ended.timed_out {
            process.end = End::Timeout;
        }
        for_process(process)
    };
    with_last_error(apply_result(outcome, run.result), run.last_error)
}

/// The outcome the agent's own finish call names.
fn reported(finish: &Finish, code: i32) -> Outcome {
    let (status, reason) = match finish.status.as_str() {
        "done" => (Status::DONE, ""),
        "needs_input" => (
            Status::BLOCKED,
            first_non_empty(&[&finish.reason, &finish.summary]),
        ),
        _ => (
            Status::FAILED,
            first_non_empty(&[&finish.reason, &finish.summary, NO_REASON]),
        ),
    };
    Outcome {
        status,
        reason: reason.to_owned(),
        source: Source::AGENT,
        reported: true,
        summary: finish.summary.clone(),
        exit_code: Some(code.into()),
        ..Outcome::default()
    }
}

/// `outcome` without what the agent wrote, for a run whose mask does not open; `why` stands in for
/// its reason.
#[must_use]
pub fn withheld(mut outcome: Outcome, why: &str) -> Outcome {
    if outcome.source == Source::AGENT && !outcome.reason.is_empty() {
        why.clone_into(&mut outcome.reason);
    }
    outcome.summary.clear();
    outcome.last_error.clear();
    outcome.output_tail.clear();
    outcome
}

/// `outcome` with every secret value gone from its free text.
#[must_use]
pub fn masked(mut outcome: Outcome, masker: &Masker) -> Outcome {
    for text in [
        &mut outcome.reason,
        &mut outcome.last_error,
        &mut outcome.output_tail,
        &mut outcome.summary,
    ] {
        *text = masker.mask(text).into_owned();
    }
    outcome
}
