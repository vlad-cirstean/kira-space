use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

use kira_base::clock::{Clock as _, SystemClock};
use kira_base::time;
use kira_service::{BoxFuture, Ctx, ServiceError};
use kira_svc_store::{Connection, Db, steps, testkit as db_testkit};
use kira_wire::Json;
use kira_wire::door::{DbOpEnded, DbOpStarted, Ids, OpFinish, OpStart};
use kira_wire::oplog::Record;
use serde_json::json;

use super::*;
use crate::{block, sql, store};

#[derive(Clone, Default)]
struct Seen(Arc<Mutex<Vec<Record>>>);

impl Sink for Seen {
    fn update(&self, record: Record) {
        self.0.lock().unwrap().push(record);
    }

    fn batch(&self, records: Vec<Record>) {
        self.0.lock().unwrap().extend(records);
    }
}

fn watched() -> (Log, Seen) {
    let log = Log::new(Arc::new(SystemClock));
    let seen = Seen::default();
    log.attach(seen.clone());
    (log, seen)
}

fn of_kind(kind: &str) -> Meta {
    Meta {
        kind: kind.to_owned(),
        ..Meta::default()
    }
}

#[test]
fn an_evicted_running_operation_stays_live() {
    let (log, seen) = watched();
    let cancelled = Arc::new(AtomicBool::new(false));
    let first = log.start(&Origin::default(), of_kind("first"));
    let flag = cancelled.clone();
    first.set_cancel(move || {
        flag.store(true, Ordering::SeqCst);
        true
    });
    let others: Vec<_> = (0..FG_CAPACITY)
        .map(|_| log.start(&Origin::default(), of_kind("other")))
        .collect();
    assert_eq!(others.len(), FG_CAPACITY);
    let records = log.recent(1000);
    assert_eq!(records.len(), FG_CAPACITY);
    assert!(records.iter().all(|record| record.kind != "first"));
    assert!(log.cancel(first.id()));
    assert!(cancelled.load(Ordering::SeqCst));
    first.finish(status::CANCELLED, "");
    let seen = seen.0.lock().unwrap();
    let last = seen.iter().rev().find(|record| record.kind == "first");
    let last = last.unwrap();
    assert_eq!(last.status, status::CANCELLED);
    assert!(last.duration_ms.is_some() && !last.cancellable);
}

#[test]
fn a_cleared_cancel_never_runs() {
    for _ in 0..200 {
        let (log, _) = watched();
        let op = log.start(&Origin::default(), of_kind("fetch"));
        let calls = Arc::new(AtomicU32::new(0));
        let counted = calls.clone();
        op.set_cancel(move || {
            counted.fetch_add(1, Ordering::SeqCst);
            true
        });
        thread::scope(|scope| {
            scope.spawn(|| log.cancel(op.id()));
            scope.spawn(|| op.clear_cancel());
        });
        let before = calls.load(Ordering::SeqCst);
        assert!(!log.cancel(op.id()));
        assert_eq!(calls.load(Ordering::SeqCst), before);
    }
}

#[test]
fn concurrent_operations_emit_running_first_and_the_outcome_last() {
    let (log, seen) = watched();
    thread::scope(|scope| {
        for n in 0..64 {
            let log = log.clone();
            scope.spawn(move || {
                let op = log.start(&Origin::default(), of_kind(&format!("k{n}")));
                if let Some(step) = op.begin_step(&["commit".to_owned()], false) {
                    step.end(status::OK, None, "");
                }
                op.finish(status::OK, "");
                log.recent(50);
            });
        }
    });
    let mut by_id: HashMap<String, Vec<String>> = HashMap::new();
    for record in seen.0.lock().unwrap().iter() {
        by_id
            .entry(record.id.clone())
            .or_default()
            .push(record.status.clone());
    }
    assert_eq!(by_id.len(), 64);
    for (id, states) in by_id {
        assert_eq!(states.first().unwrap(), status::RUNNING, "{id}: {states:?}");
        assert_eq!(states.last().unwrap(), status::OK, "{id}: {states:?}");
    }
}

#[test]
fn a_repeated_background_failure_folds_into_the_first() {
    let (log, _) = watched();
    let origin = Origin {
        module: module::GIT.to_owned(),
        background: true,
        ..Origin::default()
    };
    let fail = |kind: &str, root: &str, message: &str| {
        let meta = Meta {
            repo_root: root.to_owned(),
            ..of_kind(kind)
        };
        log.start(&origin, meta).finish(status::ERROR, message);
    };
    fail("status", "/r", "fatal: x\nmore");
    fail("status", "/r", "fatal: x\nother tail");
    fail("status", "/other", "fatal: x");
    fail("fetch", "/r", "fatal: x");
    fail("status", "/r", "fatal: different");
    let records = log.recent(100);
    assert_eq!(records.len(), 4);
    let folded = records
        .iter()
        .find(|record| record.error.as_deref() == Some("fatal: x\nmore"))
        .unwrap();
    assert_eq!(folded.repeat, 2);
}

#[test]
fn a_write_command_joins_its_steps_and_a_failure_keeps_the_stderr_tail() {
    let (log, _) = watched();
    let op = log.start(&Origin::default(), of_kind("commit"));
    let argv = |words: &[&str]| {
        words
            .iter()
            .map(|word| (*word).to_owned())
            .collect::<Vec<_>>()
    };
    let add = op
        .begin_step(&argv(&["add", "it's a file"]), false)
        .unwrap();
    add.end(status::OK, Some(0), "");
    op.begin_step(&argv(&["status"]), true)
        .unwrap()
        .end(status::OK, Some(0), "");
    let push = op.begin_step(&argv(&["push"]), false).unwrap();
    push.end(status::ERROR, Some(1), "fatal: https://u:p@host refused");
    op.finish(status::ERROR, "push failed");
    let record = log.lookup(op.id()).unwrap();
    assert_eq!(
        record.command.as_deref(),
        Some(r"git add 'it'\''s a file' && git push")
    );
    assert_eq!(
        record.error.as_deref(),
        Some("push failed\n\nfatal: https://***@host refused")
    );
}

#[test]
fn the_statements_prepare() {
    db_testkit::check(sql::ALL).unwrap();
}

#[test]
fn the_two_hot_queries_use_their_indexes() {
    let conn = db_testkit::fresh(steps::KIRA).unwrap();
    let plan = |sql: &str, params: &[&str]| {
        let mut statement = conn.prepare(&format!("EXPLAIN QUERY PLAN {sql}")).unwrap();
        let rows = statement
            .query_map(rusqlite::params_from_iter(params), |row| {
                row.get::<_, String>(3)
            })
            .unwrap();
        rows.map(Result::unwrap).collect::<Vec<_>>().join("; ")
    };
    let recent = plan(sql::RECENT, &["10"]);
    assert!(
        recent.contains("SCAN op_log USING INDEX op_log_started"),
        "{recent}"
    );
    assert!(!recent.contains("TEMP"), "{recent}");
    let prune = plan(sql::PRUNE_COUNT_CATEGORY, &["git", "100"]);
    assert!(
        prune.contains("USING COVERING INDEX op_log_category (category=?)"),
        "{prune}"
    );
    assert!(!prune.contains("TEMP"), "{prune}");
}

fn row(id: &str, category: &str, at_ms: i64) -> Record {
    Record {
        id: id.to_owned(),
        started_at: time::ms_to_iso(at_ms),
        category: category.to_owned(),
        kind: "k".to_owned(),
        status: status::OK.to_owned(),
        module: "m".to_owned(),
        trigger: "user".to_owned(),
        source: "s".to_owned(),
        repeat: 1,
        ..Record::default()
    }
}

fn ids(conn: &Connection) -> Vec<String> {
    let mut ids: Vec<_> = store::recent(conn, 100)
        .unwrap()
        .into_iter()
        .map(|record| record.id)
        .collect();
    ids.sort();
    ids
}

/// A count bound must delete only what lies beyond it, and only in its own scope.
#[test]
fn pruning_keeps_the_newest_of_each_scope() {
    const DAY: i64 = 24 * 60 * 60 * 1000;
    let now = SystemClock.now();
    let base = now.timestamp().as_millisecond() - DAY;
    let seeded = || {
        let conn = db_testkit::fresh(steps::KIRA).unwrap();
        store::upsert(&conn, &row("old", "mcp", base - 40 * DAY)).unwrap();
        for i in 0..4 {
            store::upsert(&conn, &row(&format!("git{i}"), "git", base + i * 60_000)).unwrap();
            store::upsert(&conn, &row(&format!("db{i}"), "db", base + i * 60_000)).unwrap();
        }
        conn
    };

    let conn = seeded();
    store::prune(&conn, &now).unwrap();
    assert_eq!(
        ids(&conn).len(),
        8,
        "an expired row of another category goes"
    );

    let conn = seeded();
    store::prune_db(&conn, &now, 30).unwrap();
    assert_eq!(
        ids(&conn).len(),
        9,
        "database bounds touch database rows only"
    );

    let conn = seeded();
    store::prune_db(&conn, &now, 0).unwrap();
    assert_eq!(ids(&conn), ["git0", "git1", "git2", "git3", "old"]);

    let conn = seeded();
    conn.execute(sql::PRUNE_COUNT_OTHER, rusqlite::params!["db", 2])
        .unwrap();
    assert_eq!(ids(&conn), ["db0", "db1", "db2", "db3", "git2", "git3"]);

    let conn = seeded();
    conn.execute(sql::PRUNE_COUNT_CATEGORY, rusqlite::params!["db", 1])
        .unwrap();
    assert_eq!(ids(&conn), ["db3", "git0", "git1", "git2", "git3", "old"]);
}

#[derive(Default)]
struct Seams {
    cancelled: Mutex<Vec<String>>,
}

impl Retention for Seams {
    fn database_days(&self) -> i64 {
        30
    }
}

impl Canceller for Seams {
    fn cancel(&self, _: Ctx, op_id: String) -> BoxFuture<'static, Result<(), ServiceError>> {
        self.cancelled.lock().unwrap().push(op_id);
        Box::pin(async { Ok(()) })
    }
}

#[test]
fn the_service_settles_old_rows_takes_door_operations_and_stores_at_stop() {
    let conn = db_testkit::fresh(steps::KIRA).unwrap();
    let mut left = row(
        "left",
        "git",
        time::iso_to_ms("2999-01-01T00:00:00.000Z").unwrap(),
    );
    left.status = status::RUNNING.to_owned();
    store::upsert(&conn, &left).unwrap();
    let db = Db::new(conn);
    let seams = Arc::new(Seams::default());
    let service = OpLogService::new(
        db.clone(),
        Arc::new(SystemClock),
        seams.clone(),
        seams.clone(),
    );
    let (backend, ctx) = kira_service::testkit::start(vec![service.clone()]).unwrap();
    let call = |method: &str, args: Json| backend.call_raw(method, args).wait_blocking();

    let recent = |limit: i64| {
        let raw = call("OpsService.Recent", json!([{ "limit": limit }])).unwrap();
        serde_json::from_value::<Vec<Record>>(raw).unwrap()
    };
    let seeded = recent(10);
    assert_eq!(seeded[0].status, status::ERROR);
    assert_eq!(
        seeded[0].error.as_deref(),
        Some("Kira Space quit while this ran.")
    );
    assert!(call("OpsService.Recent", json!([{ "limit": 0 }])).is_err());

    service
        .opened(
            &ctx,
            OpStart {
                id: "exec".into(),
                kind: "kubectl".into(),
                target: "prod".into(),
                command: "kubectl get pods".into(),
                source: String::new(),
                task_id: "task".into(),
            },
        )
        .unwrap();
    service.database_started(DbOpStarted {
        op_id: "query".into(),
        kind: "read".into(),
        started_at: "2026-01-01T00:00:00.000Z".into(),
        connection_name: "unused".into(),
        ..DbOpStarted::default()
    });
    service.database_started(DbOpStarted {
        op_id: "private".into(),
        kind: "read".into(),
        started_at: "2026-01-01T00:00:00.000Z".into(),
        incognito: true,
        ..DbOpStarted::default()
    });
    service.database_started(DbOpStarted {
        op_id: "unknown".into(),
        kind: "nothing".into(),
        ..DbOpStarted::default()
    });
    service.database_ended(DbOpEnded {
        op_id: "private".into(),
        status: status::OK.into(),
        duration_ms: 3,
        rows: None,
        command: Some("x".repeat(70 * 1024)),
        error: None,
        path: None,
    });
    service.connections_removed(Ids { ids: Vec::new() });

    call("OpsService.Cancel", json!([{ "opId": "exec" }])).unwrap();
    call("OpsService.Cancel", json!([{ "opId": "query" }])).unwrap();
    let private = recent(10).into_iter().find(|r| r.id == "private").unwrap();
    assert!(private.command_truncated);
    service
        .closed(OpFinish {
            id: "exec".into(),
            status: status::CANCELLED.into(),
            error: "Stopped by user".into(),
        })
        .unwrap();
    assert!(recent(10).iter().all(|record| record.id != "unknown"));

    // The stop finishes what still runs and stores everything.
    backend.shutdown();
    let mut cancelled = seams.cancelled.lock().unwrap().clone();
    cancelled.sort();
    assert_eq!(cancelled, ["exec", "query"]);

    let (reader, ctx) = kira_service::testkit::start(Vec::new()).unwrap();
    let (read, held) = (ctx.clone(), db.clone());
    let rows = kira_service::testkit::wait(&ctx, async move {
        held.read(&read, |conn| store::recent(conn, 100)).await
    });
    let conn_rows = rows.unwrap().unwrap();
    reader.shutdown();
    let stored = |id: &str| conn_rows.iter().find(|record| record.id == id);
    assert!(stored("private").is_none());
    let query = stored("query").unwrap();
    assert_eq!(query.status, status::ERROR);
    assert_eq!(query.error.as_deref(), Some("app exited"));
    let exec = stored("exec").unwrap();
    assert_eq!(exec.status, status::CANCELLED);
    assert_eq!(exec.source, "MCP exec");
    assert_eq!(exec.command.as_deref(), Some("kubectl get pods"));
}

#[test]
fn a_lost_program_fails_what_it_left_running_once() {
    let (log, seen) = watched();
    let mut block = block::Block::default();
    block
        .opened(
            &log,
            OpStart {
                id: "exec".into(),
                kind: "kubectl".into(),
                ..OpStart::default()
            },
            || false,
        )
        .unwrap();
    let started = DbOpStarted {
        op_id: "query".into(),
        kind: "read".into(),
        started_at: "2026-01-01T00:00:00.000Z".into(),
        ..DbOpStarted::default()
    };
    block.database_started(&log, started);
    block.settle_all(&log, block::PROGRAM_STOPPED);
    let failed = log.recent(10);
    assert_eq!(failed.len(), 2);
    for record in &failed {
        assert_eq!(record.status, status::ERROR, "{}", record.id);
        assert_eq!(record.error.as_deref(), Some(block::PROGRAM_STOPPED));
    }
    let shown = seen.0.lock().unwrap().len();
    block.settle_all(&log, block::PROGRAM_STOPPED);
    block.database_ended(
        &log,
        &Seams::default(),
        DbOpEnded {
            op_id: "query".into(),
            status: status::OK.into(),
            duration_ms: 1,
            rows: None,
            command: None,
            error: None,
            path: None,
        },
    );
    block
        .closed(OpFinish {
            id: "exec".into(),
            status: status::OK.into(),
            error: String::new(),
        })
        .unwrap();
    assert_eq!(seen.0.lock().unwrap().len(), shown);
    assert_eq!(log.recent(10).len(), 2);
}
