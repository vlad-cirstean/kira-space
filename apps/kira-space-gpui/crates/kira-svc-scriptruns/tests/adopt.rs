#![cfg(test)]

#[path = "support/masks.rs"]
mod masks;
#[path = "support/runner.rs"]
mod runner;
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

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use futures_util::future::{self, BoxFuture};
use kira_base::mask::MASK;
use kira_svc_agentmcp::finish::Finish;
use kira_svc_agents::spawn::{Child, ChildIo, Exit, Reattachable, SpawnError, Spawner};
use kira_svc_scriptruns::adopt::{adopt_held, prune_masks, start_adopted};
use kira_svc_scriptruns::live::Runs;
use kira_svc_scriptruns::seams::{Masks, RunStore, STATE_RUNNING};
use kira_wire::Secret;
use kira_wire::runoutcome::Status;
use kira_wire::scriptruns::Run;
use tokio_util::sync::CancellationToken;

const MARKER: &str = "marker-7f3a";

/// A child that prints its output at once and exits; it notes the time limit it was given.
#[derive(Default)]
struct Scripted {
    limits: Mutex<Vec<Duration>>,
}

impl Spawner for Scripted {
    fn run<'a>(
        &'a self,
        _: &'a CancellationToken,
        _: Child<'a>,
    ) -> BoxFuture<'a, Result<Exit, SpawnError>> {
        unreachable!("an adopted run is only followed")
    }
}

impl Reattachable for Scripted {
    fn follow<'a>(
        &'a self,
        _: &'a CancellationToken,
        io: ChildIo<'a>,
    ) -> BoxFuture<'a, Result<Exit, SpawnError>> {
        let mut limits = self.limits.lock().unwrap_or_else(PoisonError::into_inner);
        limits.push(io.timeout);
        (io.stdout)(format!("got {MARKER}\n").as_bytes());
        Box::pin(future::ready(Ok(Exit {
            code: 0,
            signal: None,
            timed_out: false,
            cancelled: false,
            incomplete: false,
        })))
    }
}

struct Fixture {
    runs: Arc<Runs>,
    store: Arc<store::MemStore>,
    told: Arc<told::Recorder>,
    masks: Arc<masks::MemMasks>,
    runner: Arc<runner::FakeRunner>,
    session: Arc<Scripted>,
    _dir: tempfile::TempDir,
}

fn fixture(held: &[&str]) -> Fixture {
    let dir = tempfile::tempdir().expect("temp dir");
    let store = Arc::new(store::MemStore::default());
    let told = Arc::new(told::Recorder::default());
    let masks = Arc::new(masks::MemMasks::default());
    let session = Arc::new(Scripted::default());
    let runner = Arc::new(runner::FakeRunner {
        session: session.clone(),
        ready: true,
        port: Some(1),
        held: held.iter().map(|id| (*id).to_owned()).collect(),
        placed: Mutex::default(),
        dropped: Mutex::default(),
    });
    let parts = runs::Parts {
        store: store.clone(),
        told: told.clone(),
        scripts: Arc::new(scripts::MemScripts::default()),
        tools: Arc::new(tools::FakeTools::default()),
        masks: Some(masks.clone()),
        runner: Some(runner.clone()),
    };
    let runs = runs::runs(parts, dir.path());
    Fixture {
        runs,
        store,
        told,
        masks,
        runner,
        session,
        _dir: dir,
    }
}

impl Fixture {
    fn running(&self, id: &str, kind: &str, terminal_id: &str) {
        let run = Run {
            id: id.to_owned(),
            kind: kind.to_owned(),
            terminal_id: terminal_id.to_owned(),
            state: STATE_RUNNING.to_owned(),
            started_at: Some(0),
            ..Run::default()
        };
        self.store.insert(&run).expect("insert");
        let value = [Secret(MARKER.to_owned())];
        self.masks.seal(id, &value).expect("seal");
    }

    /// Adopts what the runner holds and follows it to its end.
    async fn adopt(&self) -> Vec<String> {
        let adopted = adopt_held(&self.runs).await;
        let ids = adopted.iter().map(|run| run.id().to_owned()).collect();
        future::join_all(start_adopted(&self.runs, adopted)).await;
        ids
    }

    fn row(&self, id: &str) -> Run {
        self.store.get(id).expect("get").expect("a stored run")
    }

    fn log(&self, id: &str) -> Vec<String> {
        let page = self.store.read_log(id, 0).expect("log");
        page.chunks.into_iter().map(|line| line.text).collect()
    }
}

#[tokio::test]
async fn a_held_run_is_followed_and_what_nothing_can_follow_is_dropped() {
    let fixture = fixture(&["script", "terminal", "unknown"]);
    fixture.running("script", "script", "");
    fixture.running("terminal", "script", "t1");

    assert_eq!(fixture.adopt().await, ["script"]);

    let dropped = fixture.runner.dropped.lock();
    let dropped = dropped.unwrap_or_else(PoisonError::into_inner).clone();
    assert_eq!(dropped, ["terminal", "unknown"]);
    let outcome = fixture.row("script").outcome.expect("an outcome");
    assert_eq!(outcome.status, Status::DONE);
    assert_eq!(fixture.log("script"), [format!("got {MASK}")]);
    let everything = format!(
        "{:?} {:?}",
        fixture
            .told
            .changed
            .lock()
            .unwrap_or_else(PoisonError::into_inner),
        fixture
            .told
            .logs
            .lock()
            .unwrap_or_else(PoisonError::into_inner),
    );
    assert!(!everything.contains(MARKER), "{everything}");
    assert_eq!(
        fixture.masks.owners().expect("owners"),
        Vec::<String>::new()
    );
}

#[tokio::test]
async fn a_run_with_an_unreadable_mask_stores_no_output() {
    let fixture = fixture(&["r1"]);
    fixture.running("r1", "script", "");
    let unreadable = fixture.masks.unreadable.lock();
    unreadable
        .unwrap_or_else(PoisonError::into_inner)
        .insert("r1".to_owned());

    fixture.adopt().await;

    let log = fixture.log("r1");
    assert_eq!(log.len(), 1);
    assert!(!log[0].contains("got"), "{}", log[0]);
}

#[tokio::test]
async fn a_run_past_its_limit_is_followed_with_no_time_left() {
    let fixture = fixture(&["r1"]);
    // Started at the epoch.
    fixture.running("r1", "script", "");

    fixture.adopt().await;

    let limits = fixture.session.limits.lock();
    let limits = limits.unwrap_or_else(PoisonError::into_inner).clone();
    assert_eq!(limits, [Duration::from_millis(1)]);
}

#[tokio::test]
async fn an_adopted_smart_run_settles_with_the_finish_stored_before_the_quit() {
    let fixture = fixture(&["r1"]);
    fixture.running("r1", "smart", "");
    let finish = Finish {
        status: "done".to_owned(),
        summary: format!("used {MARKER}"),
        reason: String::new(),
    };
    fixture.store.set_finish("r1", &finish).expect("finish");

    fixture.adopt().await;

    let outcome = fixture.row("r1").outcome.expect("an outcome");
    assert!(outcome.reported);
    assert_eq!(outcome.summary, format!("used {MASK}"));
}

#[tokio::test]
async fn an_unreadable_mask_withholds_what_the_agent_wrote() {
    let fixture = fixture(&["r1"]);
    fixture.running("r1", "smart", "");
    let unreadable = fixture.masks.unreadable.lock();
    unreadable
        .unwrap_or_else(PoisonError::into_inner)
        .insert("r1".to_owned());
    let finish = Finish {
        status: "needs_input".to_owned(),
        reason: format!("which of {MARKER}"),
        summary: format!("used {MARKER}"),
    };
    fixture.store.set_finish("r1", &finish).expect("finish");

    fixture.adopt().await;

    let outcome = fixture.row("r1").outcome.expect("an outcome");
    assert_eq!(outcome.status, Status::BLOCKED);
    let stored = format!("{outcome:?}");
    assert!(!stored.contains(MARKER), "{stored}");
}

#[test]
fn a_mask_nothing_follows_is_pruned() {
    let fixture = fixture(&[]);
    fixture.running("keep", "script", "");
    fixture.running("gone", "script", "");

    prune_masks(&fixture.runs, &["keep".to_owned()]);

    assert_eq!(fixture.masks.owners().expect("owners"), ["keep"]);
}
