//! Every way a run starts, waits for an answer or is ended from outside. Starts go one at a time:
//! the plan, the live check, the claim, the hash check and the insert happen under one lock.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};

use futures_util::future::{self, BoxFuture};
use jiff::tz::TimeZone;
use jiff::{Timestamp, ZonedDateTime};
use kira_base::ids;
use kira_base::sync::lock;
use kira_messages::messages::catalog::backend::{
    CORE_SCRIPT_RUN_ANSWERED_BODY, CORE_SCRIPT_RUN_CHANGED_SINCE_PREVIEW_BODY,
    CORE_SCRIPT_RUN_EXPIRED_BODY, CORE_SCRIPT_RUN_MCP_SMART_BODY, CORE_SCRIPT_RUN_NO_SCHEDULE_BODY,
};
use kira_messages::text::backend::{CoreScriptRunFillInBody, CoreScriptRunMcpSecretBody};
use kira_svc_agents::outcome::{
    End, Kind, Process, STOPPED_BY_YOU, for_process, skipped, with_output_tail,
};
use kira_svc_scripts::env_binding::OFF;
use kira_svc_scripts::model::{DIR_MODE_WORKTREE, KIND_SCRIPT, KIND_SMART};
use kira_svc_scripts::{cron, work_dir};
use kira_svc_terminal::backend::CloseCause;
use kira_wire::Secret;
use kira_wire::runoutcome::{Source, Status};
use kira_wire::scriptruns::{Preview, Run, RunArgs, StartArgs, Started, TerminalStart, Trigger};
use kira_wire::scripts::{CustomScript, Schedule};
use tokio_util::sync::CancellationToken;

use crate::adopt::{adopt_held, own_limit, prune_masks, start_adopted};
use crate::error::{ErrorKind, RunError};
use crate::headless::{self, Driven, new_run, record_unstarted};
use crate::launches::{Bound, Launches, TTL};
use crate::live::{Refused, Runs};
use crate::model::{Planned, RunMode};
use crate::offer::{Offer, already_running};
use crate::plan::Planner;
use crate::resume::{AgentLaunch, Resume, gone, not_found};
use crate::scheduler::{REMOVED, TURNED_OFF};
use crate::seams::{Fire, Missed, Replan, STATE_RUNNING, STATE_WAITING, Skip, WallTimer};
use crate::smart;

const DECLINED: &str = "you declined it";
const MISSED_BUSY: &str = "missed: the previous start of this script was still in progress";

/// Takes the future that drives a started run to its end.
pub type Spawn = Arc<dyn Fn(BoxFuture<'static, ()>) + Send + Sync>;

/// What a terminal tab of a script run starts with. `env` can carry secrets, so this has no
/// `Debug`.
pub struct TabRun {
    pub run_id: String,
    pub cwd: String,
    pub command: String,
    pub env: Vec<(String, Secret)>,
}

pub struct Starter {
    runs: Arc<Runs>,
    planner: Planner,
    timer: Arc<dyn WallTimer>,
    spawn: Spawn,
    /// Planned tab runs whose terminal has not opened yet.
    tabs: Launches<Planned>,
    /// Shared with [`Resume`], which fills it.
    agents: Arc<Launches<AgentLaunch>>,
    /// The launch files of conversations open in a terminal, by terminal id.
    conversations: Mutex<HashMap<String, AgentLaunch>>,
    starting: Arc<tokio::sync::Mutex<()>>,
}

impl Starter {
    pub fn new(
        runs: Arc<Runs>,
        planner: Planner,
        timer: Arc<dyn WallTimer>,
        agents: Arc<Launches<AgentLaunch>>,
        spawn: Spawn,
    ) -> Self {
        Self {
            tabs: Launches::new(Arc::clone(&timer)),
            runs,
            planner,
            timer,
            spawn,
            agents,
            conversations: Mutex::default(),
            starting: Arc::default(),
        }
    }

    /// The lock that every start holds, for [`Offer::new`].
    pub fn start_lock(&self) -> Arc<tokio::sync::Mutex<()>> {
        Arc::clone(&self.starting)
    }

    /// Resolves a run as a start would, without starting it.
    pub async fn preview(&self, args: RunArgs) -> Result<Preview, RunError> {
        let mode = RunMode {
            informational: true,
            ..RunMode::default()
        };
        Ok(self.planner.plan(args, mode).await?.preview)
    }

    /// Starts what the preview showed: a smart script runs headless, a normal one answers with the
    /// token its terminal tab opens with.
    pub async fn start(&self, args: StartArgs) -> Result<Started, RunError> {
        let (args, hash) = split(args);
        let _starting = self.starting.lock().await;
        let mut planned = self.planner.plan(args, RunMode::default()).await?;
        let (task, branch) = planned
            .preview
            .ade
            .as_ref()
            .map_or_else(Default::default, |ade| {
                (ade.task_id.clone(), ade.branch_id.clone())
            });
        let live = self
            .runs
            .journal
            .store
            .running(&planned.script.id, &task, &branch)?;
        if live.is_some() {
            return Err(already_running(&planned.script.name));
        }
        let smart = planned.script.kind == KIND_SMART;
        let preview = &planned.preview;
        let claims = planned.dir.mode == DIR_MODE_WORKTREE
            && preview.blocker.is_empty()
            && preview.missing.is_empty()
            && (smart || planned.dir.pending);
        // A tab run takes no claim: it only needs the worktree to be there.
        if claims {
            planned = self.claimed_plan(&planned, smart).await?;
        }
        check_start(&planned, &hash)?;
        if smart {
            let run = new_run(&planned, None, self.runs.now());
            let driven = smart::launch(Arc::clone(&self.runs), planned, run, false).await?;
            Ok(self.launched(driven))
        } else {
            self.tab(planned)
        }
    }

    fn launched(&self, driven: Driven) -> Started {
        (self.spawn)(driven.drive);
        driven.started
    }

    /// Keeps a planned tab run until its terminal asks for it.
    fn tab(&self, planned: Planned) -> Result<Started, RunError> {
        work_dir::prepare(&planned.dir).map_err(RunError::bad_request)?;
        if self.runs.live().is_closed() {
            return Err(self.runs.refusal(Refused::Closing));
        }
        let cwd = planned.dir.path.clone();
        let bound = Bound::Script(planned.script.id.clone());
        let token = self.tabs.put(bound, planned)?;
        Ok(Started {
            run_id: String::new(),
            terminal: Some(TerminalStart { token, cwd }),
        })
    }

    /// Makes a missing worktree and plans against it; `keep` holds the branch claim in the plan.
    async fn claimed_plan(&self, planned: &Planned, keep: bool) -> Result<Planned, RunError> {
        let (Some(tasks), Some(ade)) = (&self.runs.tasks, &planned.preview.ade) else {
            return Err(RunError::internal("a worktree run without a task board"));
        };
        let claim = tasks
            .claim(&ade.task_id, &ade.branch_id, &planned.script.name)
            .await
            .map_err(|error| RunError::bad_request(error.to_string()))?;
        // A claim that is not kept is released here.
        let claim = keep.then_some(claim);
        let mut mode = planned.mode.clone();
        mode.claimed |= keep;
        let mut again = self.planner.plan(planned.args.clone(), mode).await?;
        again.claim = claim;
        again.trigger = planned.trigger.clone();
        Ok(again)
    }

    /// Continues a smart run that a restart cut off.
    pub async fn resume(&self, resume: &Resume, run_id: &str) -> Result<Started, RunError> {
        let _starting = self.starting.lock().await;
        resume.resume(run_id).await
    }

    /// Opens the run of a script's terminal tab. `token` is what [`Starter::start`] gave; without
    /// one the saved script runs as it is. A blocked folder records a failed run, so the attempt
    /// shows in the list.
    pub async fn begin(
        &self,
        script_id: &str,
        terminal_id: &str,
        token: &str,
    ) -> Result<TabRun, RunError> {
        let script = self.script(script_id)?;
        let planned = if !token.is_empty() {
            let bound = Bound::Script(script_id.to_owned());
            let planned = self.tabs.take(token, &bound).ok_or_else(|| {
                RunError::new(ErrorKind::Conflict, CORE_SCRIPT_RUN_EXPIRED_BODY.text())
            })?;
            Some(planned)
        } else if script.environment.is_empty() || script.environment == OFF {
            None
        } else {
            // A launch without a planned run still reads the script's environment.
            let args = RunArgs {
                script_id: script_id.to_owned(),
                ..RunArgs::default()
            };
            let mode = RunMode {
                informational: true,
                ..RunMode::default()
            };
            let mut planned = self.planner.plan(args, mode).await?;
            if !planned.preview.blocker.is_empty() {
                return Err(RunError::bad_request(planned.preview.blocker));
            }
            // Only the environment comes from this plan: the run records no param and no task.
            planned.trigger = Trigger::TERMINAL;
            planned.params = Vec::new();
            planned.preview.ade = None;
            Some(planned)
        };

        let now = self.runs.now();
        let (mut run, dir, env, masker) = match planned {
            Some(planned) => {
                let run = new_run(&planned, None, now);
                let masker = planned.secrets.masker().clone();
                (run, planned.dir, planned.env, masker)
            }
            None => {
                let dir = work_dir::resolve(
                    &script.dir_mode,
                    &script.working_dir,
                    &script.id,
                    &self.runs.home,
                );
                let run = plain_run(&script, Trigger::TERMINAL, STATE_RUNNING, now);
                let run = Run {
                    started_at: Some(now),
                    cwd: dir.path.clone(),
                    command: script.command.clone(),
                    ..run
                };
                (run, dir, Vec::new(), Default::default())
            }
        };
        KIND_SCRIPT.clone_into(&mut run.kind);
        terminal_id.clone_into(&mut run.terminal_id);
        if let Err(why) = work_dir::prepare(&dir) {
            record_unstarted(&self.runs, run, &why);
            return Err(RunError::bad_request(why));
        }
        self.runs.journal.store.insert(&run)?;
        self.runs.journal.tell(&run);
        self.runs
            .live()
            .track_terminal(terminal_id, &run.id, Some(masker));
        Ok(TabRun {
            run_id: run.id,
            cwd: dir.path,
            command: run.command,
            env,
        })
    }

    /// Takes the env of a terminal that continues a conversation; its launch files stay until the
    /// terminal exits.
    pub fn begin_agent(
        &self,
        token: &str,
        command: &str,
        terminal_id: &str,
    ) -> Result<Vec<(std::ffi::OsString, std::ffi::OsString)>, RunError> {
        let bound = Bound::Command(command.to_owned());
        let launch = self.agents.take(token, &bound).ok_or_else(|| {
            RunError::new(ErrorKind::Conflict, CORE_SCRIPT_RUN_EXPIRED_BODY.text())
        })?;
        let env = launch.env.clone();
        lock(&self.conversations).insert(terminal_id.to_owned(), launch);
        Ok(env)
    }

    /// A tab whose child never started.
    pub fn failed(&self, run_id: &str, why: &str) -> Result<(), RunError> {
        if let Some(run) = self.runs.journal.store.get(run_id)? {
            self.runs.live().end_terminal(&run.terminal_id);
        }
        let outcome = for_process(Process {
            end: End::StartError,
            error: why,
            ..Process::default()
        });
        let done = self
            .runs
            .journal
            .store
            .finish_by_run(run_id, &outcome, self.runs.now());
        self.runs.journal.finished(done);
        Ok(())
    }

    /// How a terminal ended; a second call for it does nothing.
    pub fn exited(&self, terminal_id: &str, code: i32, cause: CloseCause) {
        // A continued conversation has no run row.
        let conversation = lock(&self.conversations).remove(terminal_id);
        if conversation.is_some() {
            return;
        }
        let end = match cause {
            CloseCause::None => End::Exit,
            CloseCause::User => End::User,
            CloseCause::Window => End::Window,
            CloseCause::Quit => End::Quit,
        };
        let mut outcome = for_process(Process {
            kind: Kind::Script,
            end,
            exit_code: code,
            app: &self.runs.app,
            ..Process::default()
        });
        if let Some(ended) = self.runs.live().end_terminal(terminal_id)
            && outcome.status == Status::FAILED
        {
            outcome = with_output_tail(outcome, &ended.tail);
        }
        let done =
            self.runs
                .journal
                .store
                .finish_by_terminal(terminal_id, &outcome, self.runs.now());
        self.runs.journal.finished(done);
    }

    pub fn stop(&self, run_id: &str) -> Result<(), RunError> {
        let run = self.runs.journal.store.get(run_id)?.ok_or_else(not_found)?;
        if run.state == STATE_WAITING {
            self.skip_waiting(Skip::Run(run_id), STOPPED_BY_YOU, Source::USER);
        } else if run.state != STATE_RUNNING {
        } else if run.kind == KIND_SMART || run.terminal_id.is_empty() {
            self.runs.live().stop(run_id);
        } else {
            self.runs.journal.told.close_terminal(&run.terminal_id);
        }
        Ok(())
    }

    /// Settles what an earlier process left, in this order: the runs the runner still holds are
    /// read, every other live row ends as interrupted and is offered, their masks go, then the held
    /// runs are followed. `terminals` are the runs whose terminal reattached. Call once, before
    /// anything starts a run.
    pub async fn recover(&self, offer: &Offer, terminals: &[Run]) -> Result<(), RunError> {
        let adopted = adopt_held(&self.runs).await;
        let mut keep: Vec<String> = adopted.iter().map(|run| run.id().to_owned()).collect();
        let held = keep.len();
        for run in terminals {
            // Its mask died with the process that started it, so no output is kept.
            self.runs
                .live()
                .track_terminal(&run.terminal_id, &run.id, None);
            keep.push(run.id.clone());
        }
        let outcome = for_process(Process {
            end: End::Restart,
            app: &self.runs.app,
            ..Process::default()
        });
        let store = &self.runs.journal.store;
        for run in store.fail_running(&outcome, self.runs.now(), &keep)? {
            self.runs.journal.tell(&run);
        }
        prune_masks(&self.runs, &keep[..held]);
        offer.set(store.take_restore()?);
        let why = format!("Kira {} closed before you answered", self.runs.app);
        self.skip_waiting(Skip::All, &why, Source::RESTART);
        self.runs.journal.purge();
        for follow in start_adopted(&self.runs, adopted) {
            (self.spawn)(follow);
        }
        Ok(())
    }

    /// Takes no more runs, ends or detaches those of this process and drops every unused launch.
    pub async fn close(&self) {
        self.planner.closing.cancel();
        self.runs.live().close().await;
        self.tabs.clear();
        self.agents.clear();
        let conversations = std::mem::take(&mut *lock(&self.conversations));
        drop(conversations);
    }

    /// Drops expired launches, with their secrets and files, until `stop`.
    pub async fn sweep_launches(&self, stop: CancellationToken) {
        loop {
            tokio::select! {
                () = stop.cancelled() => return,
                () = self.timer.after(TTL) => {}
            }
            self.tabs.sweep();
            self.agents.sweep();
        }
    }

    /// The run once it is no longer running or waiting, or its row as it is when `until` fires.
    pub async fn wait(&self, run_id: &str, until: &CancellationToken) -> Result<Run, RunError> {
        // Subscribed before the row is read, so an end between the two is not missed.
        let mut ends = self.runs.live().ends();
        loop {
            let run = self.runs.journal.store.get(run_id)?.ok_or_else(not_found)?;
            if run.state != STATE_RUNNING && run.state != STATE_WAITING {
                return Ok(run);
            }
            tokio::select! {
                changed = ends.changed() => {
                    if changed.is_err() {
                        return Ok(run);
                    }
                }
                () = until.cancelled() => return Ok(run),
            }
        }
    }

    fn script(&self, id: &str) -> Result<CustomScript, RunError> {
        self.runs.scripts.get(id)?.ok_or_else(gone)
    }

    fn skip_waiting(&self, which: Skip<'_>, reason: &str, source: Source) {
        let now = self.runs.now();
        let journal = &self.runs.journal;
        let runs = match journal.store.skip_waiting(which, reason, source, now) {
            Ok(runs) => runs,
            Err(error) => {
                tracing::warn!(scope = "scriptruns", %error, "skip waiting");
                return;
            }
        };
        for run in &runs {
            journal.tell(run);
            journal.told.prompt_closed(&run.id);
        }
        if !runs.is_empty() {
            journal.purge();
            journal.live.ended();
        }
    }
}

/// Starts of a script on its schedule: a due time, Run now and an accepted prompt.
impl Starter {
    fn scheduled(&self, id: &str) -> Result<(CustomScript, Schedule), RunError> {
        let script = self.script(id)?;
        let Some(schedule) = script.schedule.clone() else {
            return Err(RunError::new(
                ErrorKind::Conflict,
                CORE_SCRIPT_RUN_NO_SCHEDULE_BODY.text(),
            ));
        };
        Ok((script, schedule))
    }

    /// `secrets` are the values typed into the prompt; they fill secret params only.
    pub async fn schedule_preview(
        &self,
        script_id: &str,
        secrets: &BTreeMap<String, Vec<String>>,
    ) -> Result<Preview, RunError> {
        let (script, schedule) = self.scheduled(script_id)?;
        let mode = RunMode {
            headless: true,
            informational: true,
            ..RunMode::default()
        };
        let args = schedule_args(&script, &schedule, secrets);
        Ok(self.planner.plan(args, mode).await?.preview)
    }

    async fn headless_plan(&self, args: RunArgs) -> Result<Planned, RunError> {
        let mode = RunMode {
            headless: true,
            ..RunMode::default()
        };
        self.planner.plan(args, mode).await
    }

    /// Refuses a second live run of a script; `except` is the waiting row being answered.
    fn not_overlapping(
        &self,
        script: &CustomScript,
        schedule: &Schedule,
        except: &str,
    ) -> Result<(), RunError> {
        match self.runs.journal.store.active(&script.id, except)? {
            Some(active) => Err(RunError::new(
                ErrorKind::Conflict,
                self.overlap(schedule, &active),
            )),
            None => Ok(()),
        }
    }

    /// Why a scheduled run cannot start beside the script's active one.
    fn overlap(&self, schedule: &Schedule, active: &Run) -> String {
        if active.state == STATE_WAITING {
            let due = self.clock_text(active.created_at, &schedule.timezone);
            return format!("the previous run is still waiting for your answer (due {due})");
        }
        let started = active.started_at.unwrap_or(active.created_at);
        let started = self.clock_text(started, &schedule.timezone);
        format!("the previous run is still running (started {started})")
    }

    fn clock_text(&self, ms: i64, zone: &str) -> String {
        let local = self.timer.now();
        let zone = cron::zone(zone, local.time_zone()).unwrap_or(TimeZone::UTC);
        let at = Timestamp::from_millisecond(ms).unwrap_or_default();
        at.to_zoned_datetime(zone).strftime("%H:%M").to_string()
    }

    /// Starts a planned scheduled run; `existing` is the waiting row the user accepted. A run in a
    /// worktree holds the board's claim until it ends.
    async fn start_scheduled(
        &self,
        mut planned: Planned,
        existing: Option<&Run>,
    ) -> Result<Started, RunError> {
        planned.trigger = Trigger::SCHEDULED;
        if planned.dir.mode == DIR_MODE_WORKTREE {
            planned = self.claimed_plan(&planned, true).await?;
        }
        let smart = planned.script.kind == KIND_SMART;
        // A smart run keeps its own limit, from its smart block.
        if !smart {
            (planned.timeout, planned.timeout_text) =
                own_limit(Some(&planned.script), &planned.trigger);
        }
        let run = new_run(&planned, existing, self.runs.now());
        let runs = Arc::clone(&self.runs);
        let waiting = existing.is_some();
        let driven = if smart {
            smart::launch(runs, planned, run, waiting).await?
        } else {
            headless::launch(runs, planned, run, waiting)?
        };
        Ok(self.launched(driven))
    }

    /// Starts a script's scheduled run at once, after the confirm prompt.
    pub async fn run_schedule_now(
        &self,
        script_id: &str,
        hash: &str,
        secrets: &BTreeMap<String, Vec<String>>,
    ) -> Result<Started, RunError> {
        let _starting = self.starting.lock().await;
        let (script, schedule) = self.scheduled(script_id)?;
        self.not_overlapping(&script, &schedule, "")?;
        let args = schedule_args(&script, &schedule, secrets);
        let planned = self.headless_plan(args).await?;
        check_start(&planned, hash)?;
        self.start_scheduled(planned, None).await
    }

    /// Starts a waiting scheduled run that the user accepted. `hash` is the preview they saw.
    pub async fn confirm_accept(
        &self,
        run_id: &str,
        hash: &str,
        secrets: &BTreeMap<String, Vec<String>>,
    ) -> Result<Started, RunError> {
        let _starting = self.starting.lock().await;
        let run = self.runs.journal.store.get(run_id)?.ok_or_else(not_found)?;
        if run.state != STATE_WAITING {
            return Err(RunError::new(
                ErrorKind::Conflict,
                CORE_SCRIPT_RUN_ANSWERED_BODY.text(),
            ));
        }
        let script = self.runs.scripts.get(&run.script_id)?;
        let removed = script.is_none();
        let found = script.and_then(|script| {
            let schedule = script.schedule.clone();
            schedule.map(|schedule| (script, schedule))
        });
        let Some((script, schedule)) = found else {
            let reason = if removed { REMOVED } else { TURNED_OFF };
            self.skip_waiting(Skip::Run(run_id), reason, Source::SCHEDULE);
            return Err(RunError::new(ErrorKind::Conflict, reason));
        };
        self.not_overlapping(&script, &schedule, run_id)?;
        let args = schedule_args(&script, &schedule, secrets);
        let planned = self.headless_plan(args).await?;
        check_start(&planned, hash)?;
        self.start_scheduled(planned, Some(&run)).await
    }

    /// Ends a waiting run without running it; an answered one is left alone.
    pub fn confirm_decline(&self, run_id: &str) {
        self.skip_waiting(Skip::Run(run_id), DECLINED, Source::USER);
    }

    /// Records a due time that started nothing.
    fn skip(&self, script: &CustomScript, due: &ZonedDateTime, reason: &str) {
        let outcome = skipped(reason, Source::SCHEDULE);
        let now = self.runs.now();
        let due = due.timestamp().as_millisecond();
        let mut run = plain_run(script, Trigger::SCHEDULED, &outcome.status.0, due);
        run.finished_at = Some(now);
        run.outcome = Some(outcome);
        self.runs.journal.record(&run);
    }

    /// The script while its schedule is on; a due time of any other one is dropped.
    fn still_scheduled(&self, id: &str) -> Result<Option<(CustomScript, Schedule)>, RunError> {
        let script = self.runs.scripts.get(id)?;
        Ok(script.and_then(|script| {
            let schedule = script.schedule.clone().filter(|schedule| schedule.enabled);
            schedule.map(|schedule| (script, schedule))
        }))
    }

    /// One due time: a skipped row, a waiting row with its prompt, or the run itself.
    async fn due(&self, script_id: &str, due: &ZonedDateTime) -> Result<(), RunError> {
        let _starting = self.starting.lock().await;
        let Some((script, schedule)) = self.still_scheduled(script_id)? else {
            return Ok(());
        };
        if let Err(error) = self.not_overlapping(&script, &schedule, "") {
            if error.kind != ErrorKind::Conflict {
                return Err(error);
            }
            self.skip(&script, due, &error.message);
            return Ok(());
        }
        let args = schedule_args(&script, &schedule, &BTreeMap::new());
        let planned = match self.headless_plan(args).await {
            Ok(planned) => planned,
            Err(error) => {
                self.skip(&script, due, &error.message);
                return Ok(());
            }
        };
        if let Some(why) = unstartable(&script, &schedule, &planned.preview) {
            self.skip(&script, due, &why);
        } else if schedule.confirm {
            let mut run = new_run(&planned, None, due.timestamp().as_millisecond());
            run.trigger = Trigger::SCHEDULED;
            STATE_WAITING.clone_into(&mut run.state);
            run.started_at = None;
            run.session_id.clear();
            if self.runs.journal.record(&run) {
                self.runs.journal.told.prompt_open(&run);
            }
        } else if let Err(error) = self.start_scheduled(planned, None).await {
            self.skip(&script, due, &error.message);
        }
        Ok(())
    }
}

/// Starts an agent asks for.
impl Starter {
    /// Refuses what an agent cannot run: a smart script, and a value for a secret param.
    fn agent_args(&self, args: &RunArgs) -> Result<(), RunError> {
        let script = self.script(&args.script_id)?;
        if script.kind == KIND_SMART {
            return Err(RunError::bad_request(CORE_SCRIPT_RUN_MCP_SMART_BODY.text()));
        }
        let secret = script
            .params
            .iter()
            .find(|param| param.secret && args.params.contains_key(&param.name));
        match secret {
            Some(param) => {
                let text = CoreScriptRunMcpSecretBody { name: &param.name };
                Err(RunError::bad_request(text.to_string()))
            }
            None => Ok(()),
        }
    }

    /// The headless run an agent asked for; a secret param takes only its saved value.
    pub async fn plan_mcp(&self, args: RunArgs) -> Result<Preview, RunError> {
        self.agent_args(&args)?;
        let mode = RunMode {
            headless: true,
            informational: true,
            ..RunMode::default()
        };
        Ok(self.planner.plan(args, mode).await?.preview)
    }

    /// Starts what [`Starter::plan_mcp`] showed.
    pub async fn start_mcp(&self, args: StartArgs) -> Result<Started, RunError> {
        let (args, hash) = split(args);
        self.agent_args(&args)?;
        let _starting = self.starting.lock().await;
        let mut planned = self.headless_plan(args).await?;
        let live = self
            .runs
            .journal
            .store
            .running(&planned.script.id, "", "")?;
        if live.is_some() {
            return Err(already_running(&planned.script.name));
        }
        check_start(&planned, &hash)?;
        planned.trigger = Trigger::MCP;
        (planned.timeout, planned.timeout_text) =
            own_limit(Some(&planned.script), &planned.trigger);
        let run = new_run(&planned, None, self.runs.now());
        let driven = headless::launch(Arc::clone(&self.runs), planned, run, false)?;
        Ok(self.launched(driven))
    }
}

impl Fire for Starter {
    fn fire<'a>(&'a self, script_id: &'a str, due: ZonedDateTime) -> BoxFuture<'a, ()> {
        Box::pin(async move {
            if let Err(error) = self.due(script_id, &due).await {
                tracing::warn!(scope = "scriptruns", script = script_id, %error, "fire");
            }
        })
    }

    fn miss<'a>(
        &'a self,
        script_id: &'a str,
        due: ZonedDateTime,
        why: Missed,
    ) -> BoxFuture<'a, ()> {
        // Without the start lock: a miss must not wait behind the start that caused it.
        let (script, schedule) = match self.still_scheduled(script_id) {
            Ok(Some(found)) => found,
            Ok(None) => return Box::pin(future::ready(())),
            Err(error) => {
                tracing::warn!(scope = "scriptruns", script = script_id, %error, "miss");
                return Box::pin(future::ready(()));
            }
        };
        let reason = match why {
            Missed::Late => format!(
                "missed: Kira {} was asleep or busy at the due time",
                self.runs.app
            ),
            // A fire still returning after its run began overlaps with that run.
            Missed::StartBusy => match self.runs.journal.store.active(script_id, "") {
                Ok(Some(active)) => self.overlap(&schedule, &active),
                _ => MISSED_BUSY.to_owned(),
            },
        };
        self.skip(&script, &due, &reason);
        Box::pin(future::ready(()))
    }

    fn retire<'a>(&'a self, script_id: &'a str, reason: &'a str) -> BoxFuture<'a, ()> {
        self.skip_waiting(Skip::Script(script_id), reason, Source::SCHEDULE);
        Box::pin(future::ready(()))
    }
}

impl Replan for Starter {
    fn plan(&self, args: RunArgs, mode: RunMode) -> BoxFuture<'_, Result<Planned, RunError>> {
        Box::pin(self.planner.plan(args, mode))
    }

    fn start(&self, args: StartArgs) -> BoxFuture<'_, Result<Started, RunError>> {
        Box::pin(Self::start(self, args))
    }

    fn claim<'a>(&'a self, planned: &'a mut Planned) -> BoxFuture<'a, Result<(), RunError>> {
        Box::pin(async move {
            *planned = self.claimed_plan(planned, true).await?;
            Ok(())
        })
    }

    fn start_resumed(&self, planned: Planned) -> BoxFuture<'_, Result<Started, RunError>> {
        Box::pin(async move {
            let run = new_run(&planned, None, self.runs.now());
            let driven = smart::launch(Arc::clone(&self.runs), planned, run, false).await?;
            Ok(self.launched(driven))
        })
    }
}

fn split(args: StartArgs) -> (RunArgs, String) {
    let run = RunArgs {
        script_id: args.script_id,
        params: args.params,
        prompt: args.prompt,
        task_id: args.task_id,
        branch_id: args.branch_id,
        list_tasks: args.list_tasks,
    };
    (run, args.hash)
}

/// Refuses a plan that cannot start: a changed script, a blocker or missing values.
fn check_start(planned: &Planned, hash: &str) -> Result<(), RunError> {
    let preview = &planned.preview;
    if preview.hash != hash {
        let text = CORE_SCRIPT_RUN_CHANGED_SINCE_PREVIEW_BODY.text();
        return Err(RunError::new(ErrorKind::Conflict, text));
    }
    if !preview.blocker.is_empty() {
        return Err(RunError::bad_request(preview.blocker.clone()));
    }
    if !preview.missing.is_empty() {
        let names = preview.missing.join(", ");
        let text = CoreScriptRunFillInBody { names: &names };
        return Err(RunError::bad_request(text.to_string()));
    }
    Ok(())
}

/// The run a schedule describes; typed secrets fill secret params, the plan fills the rest from
/// saved values.
fn schedule_args(
    script: &CustomScript,
    schedule: &Schedule,
    secrets: &BTreeMap<String, Vec<String>>,
) -> RunArgs {
    let mut params = schedule.params.clone();
    for param in script.params.iter().filter(|param| param.secret) {
        if let Some(values) = secrets.get(&param.name) {
            params.insert(param.name.clone(), values.clone());
        }
    }
    RunArgs {
        script_id: script.id.clone(),
        params,
        task_id: schedule.task_id.clone(),
        branch_id: schedule.branch_id.clone(),
        ..RunArgs::default()
    }
}

/// Why a due run cannot go ahead. With confirm on, a missing secret is fine: the prompt asks it.
fn unstartable(script: &CustomScript, schedule: &Schedule, preview: &Preview) -> Option<String> {
    if !preview.blocker.is_empty() {
        return Some(preview.blocker.clone());
    }
    let asked = |name: &str| {
        let secret = script
            .params
            .iter()
            .any(|param| param.secret && param.name == name);
        schedule.confirm && secret
    };
    let missing: Vec<&str> = preview
        .missing
        .iter()
        .map(String::as_str)
        .filter(|name| !asked(name))
        .collect();
    if missing.is_empty() {
        return None;
    }
    let mut why = format!("no value for {}", missing.join(", "));
    if !preview.secret_issue.is_empty() {
        why = format!("{why}. {}", preview.secret_issue);
    }
    Some(why)
}

/// A row with the script's own facts only.
fn plain_run(script: &CustomScript, trigger: Trigger, state: &str, created_at: i64) -> Run {
    Run {
        id: ids::new_id(),
        script_id: script.id.clone(),
        script_name: script.name.clone(),
        color: script.color.clone(),
        kind: script.kind.clone(),
        trigger,
        state: state.to_owned(),
        created_at,
        ..Run::default()
    }
}
