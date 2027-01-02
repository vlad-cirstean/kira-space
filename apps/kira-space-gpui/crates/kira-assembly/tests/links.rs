//! What links `kira.db` to the data program's file, with that program played by a fake: the
//! clean-up after its start, and the message about tabs that a save removed.

use std::path::Path;
use std::sync::mpsc;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use kira_assembly::{KeyPlace, Options, Seams, Upstream, open, start};
use kira_backend::codes;
use kira_backend::fake::Fake;
use kira_backend::message::WireError;
use kira_backend::relay::RESTARTED;
use kira_backend::testkit::{TestResult, eventually};
use kira_wire::door::{Ids, LifeStarted, LiveConnections, LiveRefs};
use kira_wire::door_in::{DOOR_LIFE_RECONCILE, DOOR_LIFE_START, DOOR_REMOVED_TABS};
use kira_wire::hostcall::{WindowEvent, WindowState};
use kira_wire::model::TabRecord;
use kira_wire::{Empty, Json, METHODS, Method};

const WAIT: Duration = Duration::from_secs(20);

/// A door call as it arrives: its one argument in a list.
fn door<A, R>(method: Method<A, R>) -> Method<[A; 1], R> {
    Method::new(method.name())
}

const ROWS: &str = "
INSERT INTO windows (key, sort_order) VALUES ('w', 0), ('w2', 1);
INSERT INTO tabs (id, window_key, connection_id, sort_order, active, kind, path, state_json)
  VALUES ('lost', 'w', 'gone', 0, 0, 'data', 'database:app', '{}'),
         ('stays', 'w', 'kept', 1, 0, 'data', 'database:app', '{}');
";

struct Run {
    backend: Arc<dyn kira_backend::Backend>,
    db: kira_assembly::Db,
    asked: mpsc::Receiver<LiveRefs>,
    removed: mpsc::Receiver<Ids>,
    program: Arc<Fake>,
    _home: tempfile::TempDir,
}

/// The clean-up tells of its end only in the log, which every test here shares.
fn log() -> TestResult<&'static Path> {
    static LOG: OnceLock<Result<tempfile::TempDir, String>> = OnceLock::new();
    let made = LOG.get_or_init(|| {
        let dir = tempfile::tempdir().map_err(|error| error.to_string())?;
        let target = kira_service::log::Target::Daily(dir.path().to_owned());
        kira_service::log::init(target, false).map_err(|error| error.to_string())?;
        Ok(dir)
    });
    Ok(made.as_ref().map_err(String::clone)?.path())
}

fn logged(line: &str) -> TestResult<usize> {
    let mut found = 0;
    for file in std::fs::read_dir(log()?)? {
        found += std::fs::read_to_string(file?.path())?.matches(line).count();
    }
    Ok(found)
}

/// Waits for one more `line` than `before`.
fn wait_logged(line: &str, before: usize) -> TestResult {
    eventually(line, || logged(line).ok().filter(|found| *found > before))?;
    Ok(())
}

/// A home with [`ROWS`], changed by `prepare`, started against a program that answers
/// `Reconcile` with `known`.
fn run(known: Option<&'static str>, prepare: fn(&Path) -> TestResult) -> TestResult<Run> {
    run_as(known, prepare, false)
}

/// [`run`] as the backend that takes over from one that ended, the app's windows still open.
fn run_as(
    known: Option<&'static str>,
    prepare: fn(&Path) -> TestResult,
    restarted: bool,
) -> TestResult<Run> {
    log()?;
    assert!(METHODS.contains(&"TabsService.Save"));
    let home = tempfile::tempdir()?;
    let seams = Seams {
        // Never the system's store.
        keyring: KeyPlace::Program,
        ..Seams::default()
    };
    let first = open(home.path(), "0.0.0", &seams)?;
    first.db.blocking_read(|conn| conn.execute_batch(ROWS))?;
    drop(first);
    prepare(home.path())?;
    let opened = open(home.path(), "0.0.0", &seams)?;
    let db = opened.db.clone();

    let program = Fake::new();
    program.on(door(DOOR_LIFE_START), |_| Ok(LifeStarted::default()));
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
        upstream: Some(Upstream::new(program.clone())),
        seams,
        restarted,
        ..Options::new(opened)
    })?;
    Ok(Run {
        backend,
        db,
        asked,
        removed,
        program,
        _home: home,
    })
}

fn tabs(db: &kira_assembly::Db) -> TestResult<Vec<String>> {
    Ok(db.blocking_read(kira_svc_tabs::tab_ids)?)
}

fn unchanged(_: &Path) -> TestResult {
    Ok(())
}

/// A run whose clean-up has dropped what the program, knowing `kept`, does not have.
fn cleaned() -> TestResult<Run> {
    let run = run(Some("kept"), unchanged)?;
    run.asked.recv_timeout(WAIT)?;
    eventually("the clean-up", || {
        tabs(&run.db).ok().filter(|ids| ids == &["stays"])
    })?;
    Ok(run)
}

/// The run's clean-up ended, as `line` says once more than `before`, without asking the program
/// or dropping a row.
fn assert_untouched(run: Run, line: &str, before: usize) -> TestResult {
    wait_logged(line, before)?;
    assert!(run.asked.try_recv().is_err());
    assert_eq!(tabs(&run.db)?, ["lost", "stays"]);
    run.backend.shutdown();
    Ok(())
}

fn save(run: &Run, tabs: Json, private: Json) -> TestResult {
    let args = serde_json::json!([{ "windowKey": "w", "tabs": tabs, "privateIds": private }]);
    run.backend
        .call_raw("TabsService.Save", args)
        .wait_blocking()?;
    Ok(())
}

#[test]
fn the_clean_up_drops_what_the_program_does_not_have() -> TestResult {
    let run = run(Some("kept"), unchanged)?;
    let live = run.asked.recv_timeout(WAIT)?;
    assert_eq!(live.tab_ids.len(), 2);
    eventually("the clean-up", || {
        tabs(&run.db).ok().filter(|ids| ids == &["stays"])
    })?;

    save(&run, serde_json::json!([]), serde_json::json!([]))?;
    assert_eq!(run.removed.recv_timeout(WAIT)?.ids, ["stays"]);
    run.backend.shutdown();
    Ok(())
}

#[test]
fn a_tab_made_private_is_not_told_as_removed() -> TestResult {
    let run = cleaned()?;
    save(&run, serde_json::json!([]), serde_json::json!(["stays"]))?;
    assert_eq!(tabs(&run.db)?, Vec::<String>::new());
    // A tab that did close, so that a message has something to say.
    let tab = serde_json::to_value([TabRecord {
        id: "next".to_owned(),
        path: "database:app".to_owned(),
        kind: "data".to_owned(),
        state: serde_json::json!({}),
        ..TabRecord::default()
    }])?;
    save(&run, tab, serde_json::json!(["stays"]))?;
    save(&run, serde_json::json!([]), serde_json::json!(["stays"]))?;
    assert_eq!(run.removed.recv_timeout(WAIT)?.ids, ["next"]);
    run.backend.shutdown();
    Ok(())
}

/// Held by a test that counts the lines of a clean-up that ended badly.
static FAILED_CLEAN_UPS: Mutex<()> = Mutex::new(());
const NOT_DONE: &str = "clean-up not done";

#[test]
fn a_clean_up_without_the_programs_list_drops_nothing() -> TestResult {
    let _one = FAILED_CLEAN_UPS.lock();
    let before = logged(NOT_DONE)?;
    let run = run(None, unchanged)?;
    run.asked.recv_timeout(WAIT)?;
    wait_logged(NOT_DONE, before)?;
    assert_eq!(tabs(&run.db)?, ["lost", "stays"]);
    run.backend.shutdown();
    Ok(())
}

#[test]
fn a_clean_up_that_cannot_read_its_own_ids_asks_nothing() -> TestResult {
    let _one = FAILED_CLEAN_UPS.lock();
    let before = logged(NOT_DONE)?;
    let run = run(Some("kept"), |home| {
        let kira = kira_svc_store::connect(&home.join("kira.db"))?;
        kira.execute_batch("ALTER TABLE ade_tasks RENAME TO away")?;
        Ok(())
    })?;
    assert_untouched(run, NOT_DONE, before)
}

#[test]
fn a_home_without_its_data_file_is_not_cleaned() -> TestResult {
    const SKIPPED: &str = "clean-up skipped";
    let before = logged(SKIPPED)?;
    let run = run(Some("kept"), |home| {
        Ok(std::fs::remove_file(home.join("data.db"))?)
    })?;
    assert_untouched(run, SKIPPED, before)
}

#[test]
fn a_restarted_program_is_not_cleaned_up_after_again() -> TestResult {
    const LEFT: &str = "clean-up left to the next launch";
    let before = logged(LEFT)?;
    let run = run(Some("kept"), unchanged)?;
    run.asked.recv_timeout(WAIT)?;
    run.program.publish(RESTARTED, &())?;
    wait_logged(LEFT, before)?;
    assert!(run.asked.try_recv().is_err());
    run.backend.shutdown();
    Ok(())
}

#[test]
fn a_backend_that_took_over_open_windows_does_not_clean_up() -> TestResult {
    const LEFT: &str = "clean-up left to the next launch";
    let before = logged(LEFT)?;
    let run = run_as(Some("kept"), unchanged, true)?;
    assert_untouched(run, LEFT, before)
}

#[test]
fn a_closed_window_tells_of_its_tabs_but_not_of_private_ones() -> TestResult {
    let run = cleaned()?;
    let tab = |id: &str| TabRecord {
        id: id.to_owned(),
        path: "database:app".to_owned(),
        kind: "data".to_owned(),
        state: serde_json::json!({}),
        ..TabRecord::default()
    };
    let both = serde_json::to_value([tab("stays"), tab("next")])?;
    save(&run, both, serde_json::json!([]))?;
    // Named private where it has no row to prune: its row in `w` stands for one a failed save
    // left behind.
    let args = serde_json::json!([{ "windowKey": "w2", "tabs": [], "privateIds": ["stays"] }]);
    run.backend
        .call_raw("TabsService.Save", args)
        .wait_blocking()?;
    run.backend.report_window(WindowState {
        event: WindowEvent::CLOSED,
        key: "w".to_owned(),
        bounds: None,
        accelerator: String::new(),
    });
    assert_eq!(run.removed.recv_timeout(WAIT)?.ids, ["next"]);
    run.backend.shutdown();
    Ok(())
}
