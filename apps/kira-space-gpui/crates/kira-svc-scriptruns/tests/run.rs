#![cfg(test)]

#[path = "support/masks.rs"]
mod masks;
#[path = "support/runs.rs"]
mod runs;
#[path = "support/scripts.rs"]
mod scripts;
#[path = "support/store.rs"]
mod store;
#[path = "support/told.rs"]
mod told;
#[path = "support/tools.rs"]
mod tools;

use std::path::Path;
use std::sync::{Arc, PoisonError};
use std::time::Duration;

use kira_base::mask::MASK;
use kira_svc_agentmcp::finish::Finish;
use kira_svc_agents::headless::{ResultEnd, RunResult};
use kira_svc_agents::outcome::{End, STOPPED_BY_YOU};
use kira_svc_scriptruns::decide::{self, Ended, SmartEnd};
use kira_svc_scriptruns::headless::{Driven, launch, new_run};
use kira_svc_scriptruns::live::{Cause, Runs};
use kira_svc_scriptruns::model::{Planned, RunMode, Secrets};
use kira_wire::Secret;
use kira_wire::runoutcome::{Source, Status};
use kira_wire::scriptruns::{Preview, Run, RunArgs, Trigger};
use kira_wire::scripts::{CustomScript, Dir, Smart};

const MARKER: &str = "marker-7f3a";

#[test]
fn a_smart_run_takes_the_first_end_that_applies() {
    let finish = Finish {
        status: "done".to_owned(),
        summary: "all fixed".to_owned(),
        reason: String::new(),
    };
    let result = RunResult {
        end: ResultEnd::MaxTurns,
        cost_usd: Some(0.5),
        denials: Vec::new(),
        text: String::new(),
    };
    let all = SmartEnd {
        cause: Some(Cause::User),
        finish: Some(&finish),
        resume_lost: true,
        result: Some(&result),
        ended: Ended {
            code: 1,
            timed_out: true,
        },
        error: Some("no such binary"),
        timeout: "15m",
        app: "Space",
        ..SmartEnd::default()
    };

    let mut run = all;
    let stopped = decide::smart(run);
    assert_eq!(stopped.reason, STOPPED_BY_YOU);

    run.cause = None;
    let reported = decide::smart(run);
    assert_eq!(reported.status, Status::DONE);
    assert!(reported.reported);

    run.finish = None;
    let lost = decide::smart(run);
    assert_eq!(lost.status, Status::FAILED);

    run.resume_lost = false;
    let turns = decide::smart(run);
    assert_ne!(turns.reason, lost.reason);

    run.result = None;
    let unstarted = decide::smart(run);
    assert!(
        unstarted.reason.contains("no such binary"),
        "{}",
        unstarted.reason
    );

    run.error = None;
    let late = decide::smart(run);
    assert!(late.reason.contains("15m"), "{}", late.reason);

    run.ended.timed_out = false;
    let exited = decide::smart(run);
    assert_eq!(exited.status, Status::FAILED);
    assert_eq!(exited.exit_code, Some(1));
}

#[test]
fn a_script_run_takes_the_first_end_that_applies() {
    let late = Ended {
        code: 1,
        timed_out: true,
    };
    let exited = Ended {
        code: 1,
        timed_out: false,
    };
    let of = |cause, run| decide::headless(cause, run, End::StartError, "30m", "Space");

    assert_eq!(of(Some(Cause::User), Err("gone")).reason, STOPPED_BY_YOU);
    assert!(of(None, Err("gone")).reason.contains("gone"));
    assert!(of(None, Ok(late)).reason.contains("30m"));
    assert_eq!(of(None, Ok(exited)).exit_code, Some(1));
    let ok = Ended::default();
    assert_eq!(of(None, Ok(ok)).status, Status::DONE);
}

struct Fixture {
    runs: Arc<Runs>,
    store: Arc<store::MemStore>,
    told: Arc<told::Recorder>,
    dir: tempfile::TempDir,
}

fn fixture() -> Fixture {
    let dir = tempfile::tempdir().expect("temp dir");
    let store = Arc::new(store::MemStore::default());
    let told = Arc::new(told::Recorder::default());
    let parts = runs::Parts {
        store: store.clone(),
        told: told.clone(),
        scripts: Arc::new(scripts::MemScripts::default()),
        tools: Arc::new(tools::FakeTools::default()),
        masks: Some(Arc::new(masks::MemMasks::default())),
        runner: None,
    };
    let runs = runs::runs(parts, dir.path());
    Fixture {
        runs,
        store,
        told,
        dir,
    }
}

fn planned(command: &str, dir: &Path) -> Planned {
    Planned {
        script: CustomScript {
            id: "s1".to_owned(),
            name: "Deploy".to_owned(),
            kind: "script".to_owned(),
            command: command.to_owned(),
            ..CustomScript::default()
        },
        dir: Dir {
            path: dir.to_string_lossy().into_owned(),
            ..Dir::default()
        },
        params: Vec::new(),
        env: vec![("API_KEY".to_owned(), Secret(MARKER.to_owned()))],
        secrets: Secrets::new(vec![Secret(MARKER.to_owned())]),
        sent: String::new(),
        smart: Smart::default(),
        mcp: Vec::new(),
        preview: Preview::default(),
        claim: None,
        args: RunArgs::default(),
        mode: RunMode::default(),
        trigger: Trigger::MANUAL,
        resume: String::new(),
        resumed_from: String::new(),
        agent: None,
        provider: String::new(),
        timeout: Duration::from_secs(60),
        timeout_text: "1m".to_owned(),
    }
}

impl Fixture {
    fn start(&self, command: &str) -> (Run, Driven) {
        let planned = planned(command, self.dir.path());
        let run = new_run(&planned, None, self.runs.now());
        match launch(self.runs.clone(), planned, run.clone(), false) {
            Ok(driven) => (run, driven),
            Err(error) => panic!("launch failed: {error}"),
        }
    }

    fn row(&self, id: &str) -> Run {
        let state = self.store.0.lock().unwrap_or_else(PoisonError::into_inner);
        let found = state.runs.iter().find(|run| run.id == id);
        found.expect("a stored run").clone()
    }

    /// Everything that left the run: rows, stored log and pushes.
    fn everything(&self) -> String {
        let state = self.store.0.lock().unwrap_or_else(PoisonError::into_inner);
        let changed = self
            .told
            .changed
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let logs = self
            .told
            .logs
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        format!("{:?} {:?} {changed:?} {logs:?}", state.runs, state.logs)
    }
}

#[tokio::test]
async fn a_failed_script_keeps_a_masked_log_and_its_last_lines() {
    let fixture = fixture();
    let (run, driven) = fixture.start("echo \"out $API_KEY\"; echo \"err $API_KEY\" >&2; exit 3");
    driven.drive.await;

    let row = fixture.row(&run.id);
    let outcome = row.outcome.expect("an outcome");
    assert_eq!(outcome.status, Status::FAILED);
    assert_eq!(outcome.exit_code, Some(3));
    assert!(outcome.output_tail.contains(&format!("out {MASK}")));
    assert_eq!(outcome.last_error, format!("err {MASK}"));
    let everything = fixture.everything();
    assert!(!everything.contains(MARKER), "{everything}");
    assert!(fixture.runs.live().ids().is_empty());
}

#[tokio::test]
async fn a_script_that_succeeded_keeps_no_tail() {
    let fixture = fixture();
    let (run, driven) = fixture.start("echo fine");
    driven.drive.await;

    let outcome = fixture.row(&run.id).outcome.expect("an outcome");
    assert_eq!(outcome.status, Status::DONE);
    assert_eq!(outcome.output_tail, "");
}

#[tokio::test]
async fn a_stop_ends_the_script_as_stopped_by_the_user() {
    let fixture = fixture();
    let (run, driven) = fixture.start("sleep 30");
    let stop = async { assert!(fixture.runs.live().stop(&run.id)) };
    tokio::join!(driven.drive, stop);

    let outcome = fixture.row(&run.id).outcome.expect("an outcome");
    assert_eq!(outcome.reason, STOPPED_BY_YOU);
    assert_eq!(outcome.source, Source::USER);
}

#[tokio::test]
async fn a_close_waits_until_each_end_is_recorded_once() {
    let fixture = fixture();
    let (ends, ending) = fixture.start("true");
    let (stays, staying) = fixture.start("sleep 30");
    let live = fixture.runs.live().clone();
    let close = async {
        live.close().await;
        // Nothing is still open when the close returns.
        assert!(fixture.row(&ends.id).finished_at.is_some());
        assert!(fixture.row(&stays.id).finished_at.is_some());
    };
    tokio::join!(ending.drive, staying.drive, close);

    let changed = fixture
        .told
        .changed
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    for run in [&ends, &stays] {
        let finished = changed
            .iter()
            .filter(|seen| seen.id == run.id && seen.finished_at.is_some());
        assert_eq!(finished.count(), 1);
    }
}
