//! Runs an earlier process left on the runner: which can be followed, and following them to their
//! end.

use std::sync::Arc;
use std::time::Duration;

use futures_util::future::BoxFuture;
use kira_base::duration::go_duration;
use kira_base::mask::Masker;
use kira_process::lines::LineWriter;
use kira_svc_agents::headless::{Handler, STREAM_STDERR, STREAM_STDOUT};
use kira_svc_agents::outcome::End;
use kira_svc_agents::provider::Provider;
use kira_svc_agents::spawn::{Exit, Reattachable, SpawnError};
use kira_svc_scripts::check::DEFAULT_SCHEDULE_TIMEOUT;
use kira_svc_scripts::model::KIND_SMART;
use kira_svc_scripts::{mcp, smart};
use kira_wire::runoutcome::Outcome;
use kira_wire::scriptruns::{Run, Trigger};
use kira_wire::scripts::{CustomScript, Smart};

use crate::decide::{self, Ended, SmartEnd};
use crate::headless::{Ending, child_io, outcome_of, session};
use crate::live::{Enrolled, Lane, Runs};
use crate::log_sink::{HIDDEN_OUTPUT, LogSink};
use crate::model::Claim;
use crate::run_files;
use crate::seams::{MaskError, RunnerPlace, STATE_RUNNING};
use crate::smart::{RunOutput, settle};

/// A run the runner kept through the last quit.
pub struct Adopted {
    run: Run,
    /// `None`: deleted since.
    script: Option<CustomScript>,
    /// `None`: the sealed mask did not open, so no output line is stored.
    masker: Option<Masker>,
    /// Smart runs only.
    agent: Option<Arc<dyn Provider>>,
}

impl Adopted {
    pub fn id(&self) -> &str {
        &self.run.id
    }

    /// Records the end of the followed run; its lines were printed before, so no tail is kept.
    fn end(
        &self,
        runs: &Runs,
        outcome: Outcome,
        sink: &LogSink,
        claim: Option<Claim>,
        entry: Enrolled,
    ) {
        let masker = self.masker.clone().unwrap_or_default();
        let ending = Ending {
            outcome,
            tail: false,
            sink,
            masker: &masker,
            claim,
            entry,
        };
        ending.record(runs, &self.run.id);
    }
}

/// Resolves the runs the runner holds that this process can follow; their ids are the ones recovery
/// keeps. A held session nothing can follow is dropped. Call it before recovery, then
/// [`start_adopted`].
pub async fn adopt_held(runs: &Runs) -> Vec<Adopted> {
    let Some(runner) = &runs.runner else {
        return Vec::new();
    };
    let mut adopted = Vec::new();
    for id in runner.held().await {
        match adoptable(runs, &id) {
            Some(run) => adopted.push(run),
            None => {
                runner.drop_run(&id).await;
                runs.drop_mask(&id);
            }
        }
    }
    adopted
}

/// Following a run needs a running row that owns no terminal and, for a smart run, an agent that
/// reads its output back.
fn adoptable(runs: &Runs, id: &str) -> Option<Adopted> {
    let run = runs.journal.store.get(id).ok().flatten()?;
    if run.state != STATE_RUNNING || !run.terminal_id.is_empty() {
        return None;
    }
    let script = runs.scripts.get(&run.script_id).ok().flatten();
    let agent = if run.kind == KIND_SMART {
        let agent = if run.provider.is_empty() {
            runs.agents.active()
        } else {
            runs.agents.of(&run.provider).ok()?
        };
        if agent.headless().is_none() || agent.streamer().is_none() {
            return None;
        }
        Some(agent)
    } else {
        None
    };
    let masker = match runs.masks.as_ref().map(|masks| masks.open(id)) {
        Some(Ok(masker)) => Some(masker),
        Some(Err(error)) => {
            let why = match error {
                MaskError::Unreadable => "unreadable".to_owned(),
                MaskError::Store(error) => error.to_string(),
            };
            tracing::warn!(scope = "scriptruns", run = id, why, "open run mask");
            None
        }
        None => None,
    };
    Some(Adopted {
        run,
        script,
        masker,
        agent,
    })
}

/// Takes each adopted run and returns the futures that follow them to their ends, for the caller to
/// spawn. A run this process no longer takes is left as it is.
pub fn start_adopted(runs: &Arc<Runs>, adopted: Vec<Adopted>) -> Vec<BoxFuture<'static, ()>> {
    let Some(runner) = &runs.runner else {
        return Vec::new();
    };
    adopted
        .into_iter()
        .filter_map(|adopted| {
            let smart = adopted.agent.clone();
            let lane = if smart.is_some() {
                Lane::Smart
            } else {
                Lane::Script
            };
            let entry = runs.live().adopt(&adopted.run.id, lane).ok()?;
            let runs = Arc::clone(runs);
            let runner = Arc::clone(runner);
            Some(match smart {
                Some(agent) => Box::pin(follow_smart(runs, runner, adopted, agent, entry))
                    as BoxFuture<'static, ()>,
                None => Box::pin(follow_headless(runs, runner, adopted, entry)),
            })
        })
        .collect()
}

/// Drops the sealed mask of every run not in `keep`: nothing follows it.
pub fn prune_masks(runs: &Runs, keep: &[String]) {
    let Some(masks) = &runs.masks else { return };
    match masks.owners() {
        Ok(owners) => {
            for owner in owners.iter().filter(|owner| !keep.contains(owner)) {
                runs.drop_mask(owner);
            }
        }
        Err(error) => tracing::warn!(scope = "scriptruns", %error, "list run masks"),
    }
}

/// What is left of a limit counted from the run's start; a run past it times out at once.
fn remaining(runs: &Runs, run: &Run, limit: Duration) -> Duration {
    let spent = run.started_at.map_or(0, |at| runs.now().saturating_sub(at));
    let spent = Duration::from_millis(spent.try_into().unwrap_or(0));
    limit.saturating_sub(spent).max(Duration::from_millis(1))
}

/// Takes the worktree claim the run held before the quit. A refusal is logged and the run is
/// followed anyway.
async fn reclaim(runs: &Runs, adopted: &Adopted) -> Option<Claim> {
    let tasks = runs.tasks.as_ref()?;
    let run = &adopted.run;
    let works_there = adopted.script.as_ref().is_some_and(|s| s.use_ade_dir);
    if !works_there || run.branch_id.is_empty() {
        return None;
    }
    match tasks
        .claim(&run.task_id, &run.branch_id, &run.script_name)
        .await
    {
        Ok(claim) => Some(claim),
        Err(error) => {
            tracing::warn!(scope = "scriptruns", run = %run.id, %error, "reclaim worktree");
            None
        }
    }
}

/// The limit of an adopted normal script, from its current definition.
fn headless_limit(runs: &Runs, adopted: &Adopted) -> (Duration, String) {
    match &runs.schedule_limit {
        Some(limit) => (limit.wait, limit.text.clone()),
        None => own_limit(adopted.script.as_ref(), &adopted.run.trigger),
    }
}

/// A background script's time limit: its `mcp` block's for an agent's run, else its schedule's,
/// else the default.
pub(crate) fn own_limit(script: Option<&CustomScript>, trigger: &Trigger) -> (Duration, String) {
    let parse = |text: &str| go_duration(text).and_then(|d| Duration::try_from(d).ok());
    let default = (
        parse(DEFAULT_SCHEDULE_TIMEOUT),
        DEFAULT_SCHEDULE_TIMEOUT.to_owned(),
    );
    let own = if *trigger == Trigger::MCP {
        script.map(|script| {
            let access = script.mcp.clone().unwrap_or_default();
            (
                Some(mcp::timeout(&access)),
                mcp::timeout_text(&access).to_owned(),
            )
        })
    } else {
        script
            .and_then(|script| script.schedule.as_ref())
            .filter(|schedule| !schedule.timeout.is_empty())
            .map(|schedule| (parse(&schedule.timeout), schedule.timeout.clone()))
    };
    let (wait, text) = own.unwrap_or(default);
    (wait.unwrap_or(Duration::from_secs(30 * 60)), text)
}

/// Runs an adopted child to its end.
async fn follow(
    session: &Arc<dyn Reattachable>,
    entry: &Enrolled,
    stdout: &mut (dyn FnMut(&[u8]) + Send),
    stderr: &mut (dyn FnMut(&[u8]) + Send),
    timeout: Duration,
) -> Result<Exit, SpawnError> {
    let io = child_io(stdout, stderr, timeout);
    session.follow(entry.token(), io).await
}

async fn follow_headless(
    runs: Arc<Runs>,
    runner: Arc<dyn RunnerPlace>,
    adopted: Adopted,
    entry: Enrolled,
) {
    let claim = reclaim(&runs, &adopted).await;
    let (limit, timeout_text) = headless_limit(&runs, &adopted);
    let run = &adopted.run;
    let sink = resume_sink(&runs, &adopted);
    let exec = async {
        let mut out = LineWriter::new(|line: String| sink.add(STREAM_STDOUT, &line));
        let mut err = LineWriter::new(|line: String| sink.add(STREAM_STDERR, &line));
        let mut stdout = |bytes: &[u8]| out.write(bytes);
        let mut stderr = |bytes: &[u8]| err.write(bytes);
        let session = session(&runner, &run.id, &entry, &sink);
        let limit = remaining(&runs, run, limit);
        let exit = follow(&session, &entry, &mut stdout, &mut stderr, limit).await;
        out.flush();
        err.flush();
        exit
    };
    let exit = sink.around(exec).await;
    if matches!(exit, Err(SpawnError::Detached)) {
        return;
    }
    let outcome = outcome_of(&runs, &run.id, &entry, exit, &timeout_text, End::Restart);
    adopted.end(&runs, outcome, &sink, claim, entry);
}

fn resume_sink(runs: &Runs, adopted: &Adopted) -> Arc<LogSink> {
    Arc::new(LogSink::resume(
        Arc::clone(&runs.journal.store),
        Arc::clone(&runs.journal.told),
        &adopted.run.id,
        adopted.masker.clone(),
    ))
}

/// Reattaches a smart run: its MCP grant comes back, its output is read as a live run's is, and it
/// settles with the finish call stored before the quit.
async fn follow_smart(
    runs: Arc<Runs>,
    runner: Arc<dyn RunnerPlace>,
    adopted: Adopted,
    agent: Arc<dyn Provider>,
    entry: Enrolled,
) {
    let run = &adopted.run;
    let grant = match runs.tools.restore(&run.id) {
        Ok(grant) => Some(grant),
        Err(error) => {
            tracing::warn!(scope = "scriptruns", run = %run.id, %error, "restore run grant");
            None
        }
    };
    let claim = reclaim(&runs, &adopted).await;
    let settings: Smart = adopted
        .script
        .as_ref()
        .and_then(|script| script.smart.clone())
        .unwrap_or_default();
    let (limit, timeout_text) = match &runs.smart_limit {
        Some(limit) => (limit.wait, limit.text.clone()),
        None => (smart::timeout(&settings), settings.timeout.clone()),
    };
    let Some(streamer) = agent.streamer() else {
        return;
    };
    let sink = resume_sink(&runs, &adopted);
    let output = RunOutput::new(Arc::clone(&sink), &runs.journal, &run.id);
    let exec = async {
        let handler: Arc<dyn Handler> = output.clone();
        let mut streams = streamer.streams(handler);
        let mut stdout = |bytes: &[u8]| streams.stdout.write(bytes);
        let mut stderr = |bytes: &[u8]| streams.stderr.write(bytes);
        let session = session(&runner, &run.id, &entry, &sink);
        let limit = remaining(&runs, run, limit);
        let exit = follow(&session, &entry, &mut stdout, &mut stderr, limit).await;
        streams.stdout.flush();
        streams.stderr.flush();
        exit
    };
    let exit = sink.around(exec).await;
    let (ended, error) = match exit {
        Ok(exit) => (Ended::from(&exit), None),
        Err(SpawnError::Detached) => return,
        Err(error) => (Ended::default(), Some(error.to_string())),
    };
    if let Some(grant) = grant {
        grant.release();
    }
    run_files::remove(&runs.home, &run.id);
    let last_error = sink.last_stderr();
    let mut outcome = settle(
        &runs,
        &run.id,
        agent.as_ref(),
        &output,
        SmartEnd {
            cause: entry.cause(),
            ended,
            error: error.as_deref(),
            timeout: &timeout_text,
            budget_usd: settings.max_budget_usd,
            last_error: &last_error,
            ..SmartEnd::default()
        },
    );
    if adopted.masker.is_none() {
        outcome = decide::withheld(outcome, HIDDEN_OUTPUT);
    }
    adopted.end(&runs, outcome, &sink, claim, entry);
}
