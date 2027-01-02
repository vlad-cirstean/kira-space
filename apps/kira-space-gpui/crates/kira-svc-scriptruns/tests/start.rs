#![cfg(test)]

#[path = "support/clock.rs"]
mod clock;
#[path = "support/planning.rs"]
mod planning;
#[path = "support/resume.rs"]
mod resuming;
#[path = "support/runner.rs"]
mod runner;
#[path = "support/runs.rs"]
mod runs;
use runs::{agents, servers};
#[path = "support/tasks.rs"]
mod tasks;

use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use futures_util::future::{self, BoxFuture};
use jiff::ZonedDateTime;
use kira_base::mask::MASK;
use kira_svc_agents::registry::Selector;
use kira_svc_agents::spawn::{Child, ChildIo, Exit, Reattachable, SpawnError, Spawner};
use kira_svc_scriptruns::error::ErrorKind;
use kira_svc_scriptruns::launches::{Launches, TTL};
use kira_svc_scriptruns::offer::Offer;
use kira_svc_scriptruns::plan::Planner;
use kira_svc_scriptruns::seams::{Fire, RunStore, STATE_RUNNING, STATE_WAITING, TaskContext};
use kira_svc_scriptruns::start::Starter;
use kira_svc_terminal::backend::CloseCause;
use kira_wire::runoutcome::{Source, Status};
use kira_wire::scriptruns::{BranchChoice, Run, RunArgs, StartArgs, Trigger};
use kira_wire::scripts::{CustomScript, Schedule, Smart};
use tokio_util::sync::CancellationToken;

const MARKER: &str = "marker-7f3a";

/// A child that the runner runs at once, without printing.
struct Quiet;

impl Spawner for Quiet {
    fn run<'a>(
        &'a self,
        _: &'a CancellationToken,
        _: Child<'a>,
    ) -> BoxFuture<'a, Result<Exit, SpawnError>> {
        runner::clean_exit()
    }
}

impl Reattachable for Quiet {
    fn follow<'a>(
        &'a self,
        _: &'a CancellationToken,
        _: ChildIo<'a>,
    ) -> BoxFuture<'a, Result<Exit, SpawnError>> {
        unreachable!("a new run is not followed")
    }
}

fn due() -> ZonedDateTime {
    match "2026-06-01T08:00:00[UTC]".parse() {
        Ok(at) => at,
        Err(error) => panic!("{error}"),
    }
}

fn script(kind: &str, command: &str) -> CustomScript {
    CustomScript {
        smart: (kind == "smart").then(|| Smart {
            timeout: "1m".to_owned(),
            ..Smart::default()
        }),
        ..planning::secret_script(kind, command)
    }
}

fn scheduled(confirm: bool) -> CustomScript {
    CustomScript {
        schedule: Some(Schedule {
            cron: "0 8 * * *".to_owned(),
            timezone: "UTC".to_owned(),
            enabled: true,
            confirm,
            ..Schedule::default()
        }),
        ..script("script", "true")
    }
}

type Driven = Arc<Mutex<Vec<BoxFuture<'static, ()>>>>;

struct Rig {
    built: runs::Built,
    starter: Arc<Starter>,
    clock: Arc<clock::FakeClock>,
    /// The runs that started and were not driven yet.
    driven: Driven,
}

impl Rig {
    fn new(script: CustomScript, mut parts: runs::Parts) -> Self {
        let scripts = Arc::new(runs::scripts::MemScripts(Mutex::new(vec![script])));
        parts.scripts = scripts.clone();
        let (tasks, agents) = (parts.tasks.clone(), parts.agents.clone());
        let built = runs::build(parts);
        let live = built.runs.live().clone();
        let planner = Planner {
            agents,
            smart_running: Box::new(move || live.smart_running()),
            home: built.runs.home.clone(),
            ..planning::planner(scripts, tasks, MARKER)
        };
        let clock = Arc::new(clock::FakeClock::at(due()));
        let driven = Driven::default();
        let spawned = driven.clone();
        let starter = Starter::new(
            built.runs.clone(),
            planner,
            clock.clone(),
            Arc::new(Launches::new(clock.clone())),
            Arc::new(move |drive| {
                let mut all = spawned.lock().unwrap_or_else(PoisonError::into_inner);
                all.push(drive);
            }),
        );
        Self {
            built,
            starter: Arc::new(starter),
            clock,
            driven,
        }
    }

    fn take_driven(&self) -> Vec<BoxFuture<'static, ()>> {
        std::mem::take(&mut *self.driven.lock().unwrap_or_else(PoisonError::into_inner))
    }

    async fn drive(&self) {
        future::join_all(self.take_driven()).await;
    }

    fn rows(&self) -> Vec<Run> {
        let state = self.built.store.0.lock();
        state.unwrap_or_else(PoisonError::into_inner).runs.clone()
    }

    /// Everything that left the runs: rows, stored log and pushes.
    fn everything(&self) -> String {
        let state = self.built.store.0.lock();
        let state = state.unwrap_or_else(PoisonError::into_inner);
        let changed = self.built.told.changed.lock();
        let changed = changed.unwrap_or_else(PoisonError::into_inner);
        let logs = self.built.told.logs.lock();
        let logs = logs.unwrap_or_else(PoisonError::into_inner);
        format!("{:?} {:?} {changed:?} {logs:?}", state.runs, state.logs)
    }

    /// Starts the script as a tab run and answers with its token.
    async fn tab_token(&self) -> String {
        let args = self.start_args().await;
        let started = self.starter.start(args).await.expect("a start");
        started.terminal.expect("a terminal").token
    }

    async fn start_args(&self) -> StartArgs {
        let args = RunArgs {
            script_id: "s1".to_owned(),
            ..RunArgs::default()
        };
        let preview = self.starter.preview(args).await;
        StartArgs {
            script_id: "s1".to_owned(),
            hash: preview.map(|preview| preview.hash).unwrap_or_default(),
            ..StartArgs::default()
        }
    }
}

#[tokio::test]
async fn two_due_times_at_once_give_one_run() {
    let rig = Rig::new(scheduled(false), runs::Parts::new());
    tokio::join!(rig.starter.fire("s1", due()), rig.starter.fire("s1", due()));

    let rows = rig.rows();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].state, STATE_RUNNING);
    assert_eq!(rows[0].trigger, Trigger::SCHEDULED);
    let outcome = rows[1].outcome.as_ref().expect("an outcome");
    assert_eq!(outcome.status, Status::SKIPPED);
    assert!(
        outcome.reason.contains("still running"),
        "{}",
        outcome.reason
    );
    rig.drive().await;
    assert_eq!(rig.rows()[0].state, Status::DONE.0);
}

#[tokio::test]
async fn a_waiting_run_is_answered_once_and_only_as_it_was_shown() {
    let rig = Rig::new(scheduled(true), runs::Parts::new());
    rig.starter.fire("s1", due()).await;
    let waiting = rig.rows().remove(0);
    assert_eq!(waiting.state, STATE_WAITING);

    let none = BTreeMap::new();
    let stale = rig
        .starter
        .confirm_accept(&waiting.id, "stale", &none)
        .await;
    assert_eq!(stale.map_err(|error| error.kind), Err(ErrorKind::Conflict));
    assert_eq!(rig.rows()[0].state, STATE_WAITING);

    let shown = rig
        .starter
        .schedule_preview("s1", &none)
        .await
        .expect("a preview");
    let started = rig
        .starter
        .confirm_accept(&waiting.id, &shown.hash, &none)
        .await
        .expect("a start");
    assert_eq!(started.run_id, waiting.id);
    let again = rig
        .starter
        .confirm_accept(&waiting.id, &shown.hash, &none)
        .await;
    assert_eq!(again.map_err(|error| error.kind), Err(ErrorKind::Conflict));
    rig.drive().await;
    let rows = rig.rows();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].state, Status::DONE.0);
}

#[tokio::test]
async fn a_refused_start_frees_the_branch_and_starts_nothing() {
    let claimed = Arc::new(Mutex::new(Vec::new()));
    let branch = BranchChoice {
        id: "b1".to_owned(),
        label: "feature".to_owned(),
        ..BranchChoice::default()
    };
    let mut parts = runs::Parts::new();
    parts.tasks = Some(Arc::new(tasks::FakeTasks {
        tasks: Vec::new(),
        context: TaskContext {
            task_id: "t1".to_owned(),
            branches: vec![branch.clone()],
            branch: Some(branch),
            worktree: "/tmp".to_owned(),
            pending: true,
            ..TaskContext::default()
        },
        busy: String::new(),
        claimed: claimed.clone(),
    }));
    let script = CustomScript {
        use_ade_dir: true,
        ..script("smart", "fix it")
    };
    let rig = Rig::new(script, parts);

    let args = StartArgs {
        script_id: "s1".to_owned(),
        task_id: "t1".to_owned(),
        hash: "stale".to_owned(),
        ..StartArgs::default()
    };
    let refused = rig.starter.start(args).await;
    assert_eq!(
        refused.map_err(|error| error.kind),
        Err(ErrorKind::Conflict)
    );
    assert!(rig.rows().is_empty());
    let held = claimed.lock().unwrap_or_else(PoisonError::into_inner);
    assert!(held.is_empty(), "{held:?}");
}

#[tokio::test]
async fn a_wait_returns_the_run_once_it_ended() {
    let rig = Rig::new(script("script", "true"), runs::Parts::new());
    let args = rig.start_args().await;
    let started = rig.starter.start_mcp(args).await.expect("a start");

    let until = CancellationToken::new();
    let (waited, ()) = tokio::join!(rig.starter.wait(&started.run_id, &until), rig.drive());
    let run = waited.expect("a run");
    assert_eq!(run.state, Status::DONE.0);
    assert_eq!(run.trigger, Trigger::MCP);
}

#[tokio::test]
async fn a_tab_run_masks_its_secret_and_spends_its_token_once() {
    let rig = Rig::new(script("script", "true"), runs::Parts::new());
    let token = rig.tab_token().await;

    let tab = rig
        .starter
        .begin("s1", "term", &token)
        .await
        .expect("a tab");
    assert!(tab.env.iter().any(|(_, value)| value.0 == MARKER));
    let spent = rig.starter.begin("s1", "term2", &token).await;
    assert_eq!(
        spent.map(|_| ()).map_err(|e| e.kind),
        Err(ErrorKind::Conflict)
    );

    let output = format!("used {MARKER}\n");
    rig.built
        .runs
        .live()
        .terminal_output("term", output.as_bytes());
    rig.starter.exited("term", 2, CloseCause::None);
    rig.starter.exited("term", 0, CloseCause::None);

    let rows = rig.rows();
    let outcome = rows[0].outcome.as_ref().expect("an outcome");
    assert_eq!(outcome.status, Status::FAILED);
    assert_eq!(outcome.output_tail, format!("used {MASK}"));
    let everything = rig.everything();
    assert!(!everything.contains(MARKER), "{everything}");
}

#[tokio::test]
async fn a_launch_token_expires() {
    let rig = Rig::new(script("script", "true"), runs::Parts::new());
    let token = rig.tab_token().await;

    let later = due().checked_add(TTL + Duration::from_secs(1));
    rig.clock.set(later.expect("a later time"));

    let late = rig.starter.begin("s1", "term", &token).await;
    assert_eq!(
        late.map(|_| ()).map_err(|e| e.kind),
        Err(ErrorKind::Conflict)
    );
    assert!(rig.rows().is_empty());
}

#[tokio::test]
async fn recovery_ends_what_was_running_offers_it_and_skips_what_waited() {
    let rig = Rig::new(script("script", "true"), runs::Parts::new());
    let store = &rig.built.store;
    for (id, state) in [("ran", STATE_RUNNING), ("asked", STATE_WAITING)] {
        let run = Run {
            id: id.to_owned(),
            script_id: "s1".to_owned(),
            kind: "script".to_owned(),
            trigger: Trigger::MANUAL,
            state: state.to_owned(),
            ..Run::default()
        };
        assert!(store.insert(&run).is_ok());
    }
    let resume = resuming::resume(
        store.clone(),
        rig.built.runs.scripts.clone(),
        rig.starter.clone(),
        rig.clock.clone(),
        rig.built.runs.home.clone(),
    );
    let offer = Offer::new(Arc::new(resume), rig.starter.start_lock());

    assert!(rig.starter.recover(&offer, &[]).await.is_ok());

    let rows = rig.rows();
    let source = |at: usize| rows[at].outcome.as_ref().map(|o| o.source.clone());
    assert_eq!(source(0), Some(Source::RESTART));
    assert_eq!(rows[1].state, Status::SKIPPED.0);
    let items = offer.state().await.expect("an offer").items;
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].run_id, "ran");
}

#[tokio::test]
async fn a_run_goes_to_the_runner_once_its_mask_is_sealed() {
    let masks = Arc::new(runs::masks::MemMasks::default());
    let runner = runner::FakeRunner::up(Arc::new(Quiet), &[]);
    let mut parts = runs::Parts::new();
    parts.masks = Some(masks.clone());
    parts.runner = Some(runner.clone());
    let rig = Rig::new(script("script", "true"), parts);
    let started = rig
        .starter
        .start_mcp(rig.start_args().await)
        .await
        .expect("a start");

    rig.drive().await;

    let placed = runner.placed.lock().unwrap_or_else(PoisonError::into_inner);
    assert_eq!(*placed, [started.run_id]);
    assert_eq!(rig.rows()[0].state, Status::DONE.0);
    let sealed = masks.sealed.lock().unwrap_or_else(PoisonError::into_inner);
    assert!(sealed.is_empty(), "the end drops the mask");
}

/// An agent CLI that is a shell script: it prints a variable of the run, then closes as done.
fn fake_claude(dir: &std::path::Path) -> Selector {
    let path = dir.join("claude");
    let text = "#!/bin/sh\ncat >/dev/null\necho \"seen $KIRA_PARAM_TOKEN\" >&2\n\
                echo '{\"type\":\"result\",\"subtype\":\"success\",\"is_error\":false}'\n";
    assert!(std::fs::write(&path, text).is_ok());
    let mode = std::fs::Permissions::from_mode(0o755);
    assert!(std::fs::set_permissions(&path, mode).is_ok());
    let path = format!("{}:/usr/bin:/bin", dir.display());
    let environ = Arc::new(move || vec![("PATH".into(), path.clone().into())]);
    runs::agents::over(environ)
}

#[tokio::test]
async fn a_smart_run_without_a_report_fails_and_keeps_its_secret_out() {
    let bin = tempfile::tempdir().expect("temp dir");
    let mut parts = runs::Parts::new();
    parts.agents = fake_claude(bin.path());
    parts.path = format!("{}:{}", bin.path().display(), parts.path);
    let rig = Rig::new(script("smart", "fix it"), parts);

    let started = rig
        .starter
        .start(rig.start_args().await)
        .await
        .expect("a start");
    rig.drive().await;

    let rows = rig.rows();
    assert_eq!(rows[0].id, started.run_id);
    let outcome = rows[0].outcome.as_ref().expect("an outcome");
    assert_eq!(outcome.status, Status::FAILED);
    assert_eq!(
        outcome.last_error,
        format!("seen {MASK}"),
        "{}",
        outcome.reason
    );
    assert!(rig.built.runs.live().ids().is_empty());
    let everything = rig.everything();
    assert!(!everything.contains(MARKER), "{everything}");
}
