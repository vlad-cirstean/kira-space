//! What links `kira.db` to the data program's file, with that program played by a fake: the
//! clean-up after its start, and the message about tabs that a save removed.

use std::sync::Arc;
use std::sync::mpsc;
use std::time::Duration;

use kira_assembly::{KeyPlace, Options, Seams, Upstream, open, start};
use kira_backend::codes;
use kira_backend::fake::Fake;
use kira_backend::message::WireError;
use kira_backend::testkit::{TestResult, eventually};
use kira_wire::door::{Ids, LiveConnections, LiveRefs};
use kira_wire::door_in::{DOOR_LIFE_RECONCILE, DOOR_LIFE_START, DOOR_REMOVED_TABS};
use kira_wire::{Empty, Json, METHODS, Method};

const WAIT: Duration = Duration::from_secs(20);

/// A door call as it arrives: its one argument in a list.
fn door<A, R>(method: Method<A, R>) -> Method<[A; 1], R> {
    Method::new(method.name())
}

const ROWS: &str = "
INSERT INTO windows (key, sort_order) VALUES ('w', 0);
INSERT INTO tabs (id, window_key, connection_id, sort_order, active, kind, path, state_json)
  VALUES ('lost', 'w', 'gone', 0, 0, 'data', 'database:app', '{}'),
         ('stays', 'w', 'kept', 1, 0, 'data', 'database:app', '{}');
";

struct Run {
    backend: Arc<dyn kira_backend::Backend>,
    db: kira_assembly::Db,
    asked: mpsc::Receiver<LiveRefs>,
    removed: mpsc::Receiver<Ids>,
    _home: tempfile::TempDir,
}

/// A home with [`ROWS`], started against a program that answers `Reconcile` with `known`.
fn run(known: Option<&'static str>) -> TestResult<Run> {
    assert!(METHODS.contains(&"TabsService.Save"));
    let home = tempfile::tempdir()?;
    let seams = Seams {
        // Never the system's store.
        keyring: KeyPlace::Program,
        ..Seams::default()
    };
    let opened = open(home.path(), "0.0.0", &seams)?;
    opened.db.blocking_read(|conn| conn.execute_batch(ROWS))?;
    let db = opened.db.clone();

    let program = Fake::new();
    program.on(door(DOOR_LIFE_START), |_| Ok(Empty {}));
    let (ask, asked) = mpsc::channel();
    program.on(door(DOOR_LIFE_RECONCILE), move |[live]: [LiveRefs; 1]| {
        ask.send(live).ok();
        match known {
            Some(id) => Ok(LiveConnections {
                connection_ids: vec![id.to_owned()],
            }),
            None => Err(WireError {
                code: codes::INTERNAL.into(),
                message: "the list was not read".to_owned(),
                details: None,
            }),
        }
    });
    let (tell, removed) = mpsc::channel();
    program.on(door(DOOR_REMOVED_TABS), move |[ids]: [Ids; 1]| {
        tell.send(ids).ok();
        Ok(Empty {})
    });
    let backend = start(Options {
        upstream: Some(Upstream::new(program)),
        seams,
        ..Options::new(opened)
    })?;
    Ok(Run {
        backend,
        db,
        asked,
        removed,
        _home: home,
    })
}

fn tabs(db: &kira_assembly::Db) -> TestResult<Vec<String>> {
    Ok(db.blocking_read(kira_svc_tabs::tab_ids)?)
}

#[test]
fn the_clean_up_drops_what_the_program_does_not_have() -> TestResult {
    let run = run(Some("kept"))?;
    let live = run.asked.recv_timeout(WAIT)?;
    assert_eq!(live.tab_ids.len(), 2);
    eventually("the clean-up", || {
        tabs(&run.db).ok().filter(|ids| ids == &["stays"])
    })?;

    let save: Json = serde_json::json!([{ "windowKey": "w", "tabs": [] }]);
    run.backend
        .call_raw("TabsService.Save", save)
        .wait_blocking()?;
    assert_eq!(run.removed.recv_timeout(WAIT)?.ids, ["stays"]);
    run.backend.shutdown();
    Ok(())
}

#[test]
fn a_clean_up_without_the_programs_list_drops_nothing() -> TestResult {
    let run = run(None)?;
    run.asked.recv_timeout(WAIT)?;
    // Shutdown ends the task that asked.
    run.backend.shutdown();
    assert_eq!(tabs(&run.db)?, ["lost", "stays"]);
    Ok(())
}
