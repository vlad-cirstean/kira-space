//! How a run ended, in words: the one wording source for script and agent runs.

use kira_base::text::cut_to;
use kira_wire::runoutcome::{Outcome, Source, Status};

use crate::cut::keep_end;
use crate::headless::{ResultEnd, RunResult};
use crate::provider::Provider;

const LAST_ERROR_CAP: usize = 1 << 10;
const OUTPUT_TAIL_CAP: usize = 8 << 10;
const MAX_DENIALS: usize = 50;

/// The reason of a run the user stopped or declined to wait for.
pub const STOPPED_BY_YOU: &str = "stopped by you";

/// The agent as outcome texts name it: `label` as a name, `command` as typed. Empty when unknown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Agent<'a> {
    pub label: &'a str,
    pub command: &'a str,
}

impl Agent<'static> {
    pub fn of(provider: &dyn Provider) -> Self {
        Self {
            label: provider.label(),
            command: provider.command(),
        }
    }
}

impl<'a> Agent<'a> {
    pub fn name(self) -> &'a str {
        if self.label.is_empty() {
            "The agent"
        } else {
            self.label
        }
    }

    fn typed(self) -> &'a str {
        if self.command.is_empty() {
            "agent"
        } else {
            self.command
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Script,
    /// A run that has to report its own end; without a report it failed.
    Agent,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum End {
    #[default]
    Exit,
    Timeout,
    StartError,
    User,
    Window,
    Quit,
    Restart,
    ResumeLost,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Process<'a> {
    pub agent: Agent<'a>,
    pub kind: Kind,
    pub end: End,
    /// Negative for a death by signal.
    pub exit_code: i32,
    /// Why it did not start; it names no secret.
    pub error: &'a str,
    /// The time limit as its file words it.
    pub timeout: &'a str,
    /// `Space` or `Studio`.
    pub app: &'a str,
}

fn ended(status: Status, source: Source, reason: impl Into<String>) -> Outcome {
    Outcome {
        status,
        source,
        reason: reason.into(),
        ..Outcome::default()
    }
}

/// How a process ended, as its outcome.
pub fn for_process(process: Process<'_>) -> Outcome {
    let Process {
        agent,
        kind,
        end,
        exit_code: code,
        error,
        timeout,
        app,
    } = process;
    let prefix = match kind {
        Kind::Agent => "no report: ",
        Kind::Script => "",
    };
    let fail = |source, reason: String| ended(Status::FAILED, source, reason);
    match end {
        End::Timeout => fail(
            Source::TIMEOUT,
            format!("{prefix}timed out after {timeout}"),
        ),
        End::StartError => fail(Source::START, format!("could not start: {error}")),
        End::ResumeLost => {
            let name = agent.name();
            fail(
                Source::START,
                format!(
                    "could not resume: {name} has no saved conversation for this run; start it again"
                ),
            )
        }
        End::User => ended(Status::CANCELLED, Source::USER, STOPPED_BY_YOU),
        End::Window => ended(
            Status::CANCELLED,
            Source::USER,
            "its window closed while it ran",
        ),
        End::Quit => fail(Source::RESTART, format!("Kira {app} quit while it ran")),
        End::Restart => fail(
            Source::RESTART,
            format!("interrupted: Kira {app} closed while it ran"),
        ),
        End::Exit => {
            let (status, reason) = match kind {
                Kind::Agent if code == 0 => (
                    Status::FAILED,
                    format!(
                        "no report: {} ended without calling finish_step",
                        agent.name()
                    ),
                ),
                Kind::Agent => (
                    Status::FAILED,
                    format!("no report: {} exited with status {code}", agent.typed()),
                ),
                Kind::Script if code == 0 => (Status::DONE, String::new()),
                Kind::Script if code < 0 => (Status::FAILED, "ended by a signal".to_owned()),
                Kind::Script => (Status::FAILED, format!("exited with status {code}")),
            };
            Outcome {
                exit_code: Some(code.into()),
                ..ended(status, Source::EXIT, reason)
            }
        }
    }
}

/// The outcome of a scheduled run that did not start; `source` is the schedule or the user.
pub fn skipped(reason: impl Into<String>, source: Source) -> Outcome {
    ended(Status::SKIPPED, source, reason)
}

/// `line` trimmed as the last error, in at most 1 KiB.
#[must_use]
pub fn with_last_error(mut outcome: Outcome, line: &str) -> Outcome {
    outcome.last_error = cut_to(line.trim(), LAST_ERROR_CAP, "").into_owned();
    outcome
}

/// The end of `tail` as the output tail, in at most 8 KiB.
#[must_use]
pub fn with_output_tail(mut outcome: Outcome, tail: &str) -> Outcome {
    outcome.output_tail = keep_end(tail.trim(), OUTPUT_TAIL_CAP).0.to_owned();
    outcome
}

/// The first of `values` that is not blank, else empty.
pub fn first_non_empty<'a>(values: &[&'a str]) -> &'a str {
    values
        .iter()
        .find(|value| !value.trim().is_empty())
        .copied()
        .unwrap_or_default()
}

/// The outcome of a closing result that ended the run in failure, `None` otherwise.
pub fn result_outcome(
    agent: Agent<'_>,
    result: Option<&RunResult>,
    exit_code: i32,
    budget_usd: f64,
) -> Option<Outcome> {
    let result = result?;
    let (source, reason) = match result.end {
        ResultEnd::Done => return None,
        ResultEnd::Budget => (
            Source::BUDGET,
            format!("stopped at the budget of {budget_usd} USD"),
        ),
        ResultEnd::MaxTurns => (Source::AGENT, "stopped at the turn limit".to_owned()),
        ResultEnd::Error => {
            let fallback = format!("{} reported an error", agent.name());
            let reason = first_non_empty(&[&result.text, &fallback]).to_owned();
            (Source::AGENT, reason)
        }
    };
    Some(Outcome {
        exit_code: Some(exit_code.into()),
        ..ended(Status::FAILED, source, reason)
    })
}

/// Adds the cost and the permission denials of a closing result.
#[must_use]
pub fn apply_result(mut outcome: Outcome, result: Option<&RunResult>) -> Outcome {
    let Some(result) = result else {
        return outcome;
    };
    outcome.cost_usd = result.cost_usd;
    if result.denials.is_empty() {
        return outcome;
    }
    let mut denials: Vec<String> = result.denials.iter().take(MAX_DENIALS).cloned().collect();
    denials.sort();
    if outcome.status != Status::DONE {
        let named = format!("{} (denied: {})", outcome.reason, denials.join(", "));
        outcome.reason = named.trim().to_owned();
    }
    outcome.permission_denials = denials;
    outcome
}
