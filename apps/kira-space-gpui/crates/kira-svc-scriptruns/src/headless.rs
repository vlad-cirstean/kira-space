//! A normal script as a background child: no tab and no stdin, its output logged.

use std::ffi::OsString;
use std::sync::Arc;
use std::time::Duration;

use futures_util::future::BoxFuture;
use kira_base::ids;
use kira_base::mask::Masker;
use kira_process::lines::LineWriter;
use kira_process::roots::SCRIPTS;
use kira_process::run::Env;
use kira_process::shell::scrub_git_env;
use kira_svc_agents::headless::{STREAM_STDERR, STREAM_STDOUT, login_argv};
use kira_svc_agents::outcome::{End, Process, for_process, with_last_error, with_output_tail};
use kira_svc_agents::spawn::{
    Child, ChildIo, Exit, LocalSpawner, Reattachable, SpawnError, Spawner,
};
use kira_svc_runner::launch::RunKind;
use kira_svc_scripts::model::KIND_SMART;
use kira_svc_scripts::work_dir;
use kira_wire::Secret;
use kira_wire::runoutcome::{Outcome, Status};
use kira_wire::scriptruns::{Run, RunTools, Started, Trigger};
use kira_wire::scripts::Dir;

use crate::decide::{self, Ended};
use crate::error::RunError;
use crate::live::{Enrolled, Lane, Runs};
use crate::log_sink::LogSink;
use crate::model::{Claim, Planned};
use crate::seams::{RunnerPlace, STATE_RUNNING};

/// From a stop to the kill.
pub const GRACE: Duration = Duration::from_secs(2);
// A child with nobody at its stdin must not wait for a password.
const GIT_PROMPT_OFF: (&str, &str) = ("GIT_TERMINAL_PROMPT", "0");

/// A run that has started: what its caller answers with, and the future that takes it to its end.
/// The caller spawns `drive`; dropping it abandons the run.
pub struct Driven {
    pub started: Started,
    pub drive: BoxFuture<'static, ()>,
}

/// The run row of a planned run; an `existing` waiting row keeps its id and due time.
pub fn new_run(planned: &Planned, existing: Option<&Run>, now: i64) -> Run {
    let preview = &planned.preview;
    let trigger = if !planned.trigger.0.is_empty() {
        planned.trigger.clone()
    } else if preview.ade.is_some() {
        Trigger::ADE
    } else {
        Trigger::MANUAL
    };
    let mut run = Run {
        id: ids::new_id(),
        script_id: planned.script.id.clone(),
        script_name: planned.script.name.clone(),
        color: planned.script.color.clone(),
        kind: planned.script.kind.clone(),
        trigger,
        state: STATE_RUNNING.to_owned(),
        cwd: planned.dir.path.clone(),
        created_at: now,
        started_at: Some(now),
        params: planned.params.clone(),
        ..Run::default()
    };
    if let Some(existing) = existing {
        run.id.clone_from(&existing.id);
        run.created_at = existing.created_at;
    }
    if planned.script.kind == KIND_SMART {
        run.model.clone_from(&preview.model);
        run.session_id = proposed_session_id(planned);
        run.prompt.clone_from(&planned.sent);
        run.resumed_from.clone_from(&planned.resumed_from);
        run.provider.clone_from(&planned.provider);
        run.tools = RunTools {
            tools: preview.tools.clone(),
            allowed_tools: preview.allowed_tools.clone(),
            mcp_servers: preview.mcp_servers.clone(),
        };
    } else {
        run.command.clone_from(&planned.script.command);
    }
    if let Some(ade) = &preview.ade {
        run.task_id.clone_from(&ade.task_id);
        run.task_title.clone_from(&ade.task_title);
        run.branch_id.clone_from(&ade.branch_id);
        run.branch_label.clone_from(&ade.branch_label);
    }
    run
}

/// A smart run's conversation id: the resumed one, a fresh one, or empty for an agent that assigns
/// its own.
fn proposed_session_id(planned: &Planned) -> String {
    if !planned.resume.is_empty() {
        return planned.resume.clone();
    }
    let assigns = planned
        .agent
        .as_ref()
        .is_some_and(|agent| agent.session_locator().is_some());
    if assigns {
        String::new()
    } else {
        ids::new_user_uuid()
    }
}

/// Records a run whose folder could not be made, so the attempt shows in the list.
pub(crate) fn record_unstarted(runs: &Runs, mut run: Run, why: &str) {
    let outcome = for_process(Process {
        end: End::StartError,
        error: why,
        ..Process::default()
    });
    run.state = outcome.status.0.to_string();
    run.outcome = Some(outcome);
    run.finished_at = Some(runs.now());
    runs.journal.record(&run);
}

/// Takes a new run into the live set and makes its folder ready.
pub(crate) fn admit(
    runs: &Runs,
    lane: Lane,
    dir: &Dir,
    run: &Run,
    existing: bool,
) -> Result<Enrolled, RunError> {
    let entry = runs
        .live()
        .enrol(&run.id, lane)
        .map_err(|refused| runs.refusal(refused))?;
    if let Err(why) = work_dir::prepare(dir) {
        if !existing {
            record_unstarted(runs, run.clone(), &why);
        }
        return Err(RunError::bad_request(why));
    }
    Ok(entry)
}

/// The runner session of a run.
pub(crate) fn session(
    runner: &Arc<dyn RunnerPlace>,
    run_id: &str,
    entry: &Enrolled,
    sink: &Arc<LogSink>,
) -> Arc<dyn Reattachable> {
    let gap = Arc::clone(sink);
    runner.run(
        run_id,
        RunKind::Script,
        entry.detach_check(),
        Box::new(move || gap.gap()),
    )
}

/// `base` without git prompts, plus the run's own variables.
pub(crate) fn child_env(mut base: Env, own: &[(String, Secret)]) -> Env {
    base.push((GIT_PROMPT_OFF.0.into(), GIT_PROMPT_OFF.1.into()));
    base.extend(
        own.iter()
            .map(|(name, value)| (OsString::from(name), OsString::from(&value.0))),
    );
    base
}

pub(crate) fn child_io<'a>(
    stdout: &'a mut (dyn FnMut(&[u8]) + Send),
    stderr: &'a mut (dyn FnMut(&[u8]) + Send),
    timeout: Duration,
) -> ChildIo<'a> {
    ChildIo {
        stdout,
        stderr,
        timeout,
        grace: GRACE,
    }
}

/// Starts a normal script under the login shell. `existing` says `run` is a waiting row to turn
/// running.
pub fn launch(
    runs: Arc<Runs>,
    mut planned: Planned,
    run: Run,
    existing: bool,
) -> Result<Driven, RunError> {
    let entry = admit(&runs, Lane::Script, &planned.dir, &run, existing)?;
    runs.journal.begin(&run, existing)?;
    if let Some(limit) = &runs.schedule_limit {
        planned.timeout = limit.wait;
        planned.timeout_text.clone_from(&limit.text);
    }
    let started = Started {
        run_id: run.id.clone(),
        terminal: None,
    };
    let drive = Box::pin(drive(runs, planned, run.id, entry));
    Ok(Driven { started, drive })
}

async fn drive(runs: Arc<Runs>, planned: Planned, run_id: String, entry: Enrolled) {
    let Planned {
        script,
        dir,
        env,
        secrets,
        claim,
        timeout,
        timeout_text,
        ..
    } = planned;
    let sink = LogSink::new(
        Arc::clone(&runs.journal.store),
        Arc::clone(&runs.journal.told),
        &run_id,
        secrets.masker().clone(),
    );
    let sink = Arc::new(sink);

    let exec = async {
        let spawner: Arc<dyn Spawner> = match (&runs.runner, runs.runner_port().await) {
            (Some(runner), Some(_)) if runs.seal(&run_id, secrets.values()) => {
                session(runner, &run_id, &entry, &sink)
            }
            _ => Arc::new(LocalSpawner),
        };
        let environ = child_env(scrub_git_env(runs.environ.clone()), &env);
        let mut out = LineWriter::new(|line: String| sink.add(STREAM_STDOUT, &line));
        let mut err = LineWriter::new(|line: String| sink.add(STREAM_STDERR, &line));
        let mut stdout = |bytes: &[u8]| out.write(bytes);
        let mut stderr = |bytes: &[u8]| err.write(bytes);
        let child = Child {
            argv: login_argv(&runs.environ, &script.command),
            env: environ,
            dir: Some(dir.path.into()),
            stdin: Vec::new(),
            io: child_io(&mut stdout, &mut stderr, timeout),
            on_start: Some(Box::new(|pid| Box::new(SCRIPTS.track(pid)))),
        };
        let exit = spawner.run(entry.token(), child).await;
        out.flush();
        err.flush();
        exit
    };
    let exit = sink.around(exec).await;
    if matches!(exit, Err(SpawnError::Detached)) {
        // The runner child goes on: no outcome, and its mask stays for the next process.
        return;
    }
    let outcome = outcome_of(&runs, &run_id, &entry, exit, &timeout_text, End::StartError);
    let ending = Ending {
        outcome,
        tail: true,
        sink: &sink,
        masker: secrets.masker(),
        claim,
        entry,
    };
    ending.record(&runs, &run_id);
}

/// How the child of a normal script ended. `lost` is what a failed run means.
pub(crate) fn outcome_of(
    runs: &Runs,
    run_id: &str,
    entry: &Enrolled,
    exit: Result<Exit, SpawnError>,
    timeout: &str,
    lost: End,
) -> Outcome {
    let ran = exit.map_err(|error| error.to_string()).map(|exit| {
        if exit.incomplete {
            tracing::warn!(
                scope = "scriptruns",
                run = run_id,
                "output may be incomplete"
            );
        }
        Ended::from(&exit)
    });
    let ran = ran.as_ref().map(|ended| *ended).map_err(String::as_str);
    decide::headless(entry.cause(), ran, lost, timeout, &runs.app)
}

/// What ending a run takes.
pub(crate) struct Ending<'a> {
    pub outcome: Outcome,
    /// Whether a failed run keeps its last lines; an adopted one printed them before.
    pub tail: bool,
    pub sink: &'a LogSink,
    pub masker: &'a Masker,
    pub claim: Option<Claim>,
    pub entry: Enrolled,
}

impl Ending<'_> {
    /// Records the end, then frees what the run held.
    pub(crate) fn record(self, runs: &Runs, run_id: &str) {
        let mut outcome = with_last_error(self.outcome, &self.sink.last_stderr());
        if self.tail && outcome.status == Status::FAILED {
            outcome = with_output_tail(outcome, &self.sink.output_tail());
        }
        let outcome = decide::masked(outcome, self.masker);
        let done = runs
            .journal
            .store
            .finish_by_run(run_id, &outcome, runs.now());
        drop(self.claim);
        runs.drop_mask(run_id);
        runs.journal.finished(done);
        drop(self.entry);
    }
}
