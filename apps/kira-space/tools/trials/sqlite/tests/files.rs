//! Go and Rust in turn on the same database files. The Go peer is built from the main module.

use std::io::{BufRead as _, BufReader, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use rusqlite::Connection;
use trial_sqlite::{Step, check, dump, info, migrate, open, steps, write};

fn manifest() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn tmp(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

fn peer() -> &'static Path {
    static PEER: OnceLock<PathBuf> = OnceLock::new();
    PEER.get_or_init(|| {
        let out = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("sqlitepeer-{}", std::process::id()));
        let status = Command::new("go")
            .args(["build", "-o"])
            .arg(&out)
            .arg("./apps/kira-space/tools/trials/sqlitepeer")
            .current_dir(manifest().join("../../../../.."))
            .status()
            .expect("go build");
        assert!(status.success(), "go build sqlitepeer");
        out
    })
}

fn go(args: &[&str]) -> String {
    let out = Command::new(peer()).args(args).output().expect("peer");
    assert!(
        out.status.success(),
        "sqlitepeer {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).expect("utf-8")
}

fn s(p: &Path) -> &str {
    p.to_str().expect("utf-8 path")
}

fn migrations(kind: &str) -> Vec<Step> {
    let dir = match kind {
        "review" => "../../../internal/gitreview/migrations",
        _ => "../../../internal/storage/migrations",
    };
    steps(&manifest().join(dir))
}

/// The Go-written files, one set for the whole run; tests work on copies.
fn fixtures() -> &'static Path {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let dir = tmp("fixtures");
        go(&["make", s(&dir)]);
        dir
    })
}

fn copy(dir: &Path, from: &str, to: &str) -> PathBuf {
    let out = dir.join(to);
    std::fs::copy(fixtures().join(from), &out).expect("copy");
    out
}

fn assert_same(a: &str, b: &str, what: &str) {
    for (n, (x, y)) in a.lines().zip(b.lines()).enumerate() {
        assert_eq!(x, y, "{what}: line {n}");
    }
    assert_eq!(a.lines().count(), b.lines().count(), "{what}: line count");
}

#[test]
fn upgrade_matches_go() {
    let dir = tmp("upgrade");
    for (file, kind) in [
        ("kira-old.db", "storage"),
        ("kira-new.db", "storage"),
        ("review.db", "review"),
    ] {
        let by_go = copy(&dir, file, &format!("go-{file}"));
        let by_rust = copy(&dir, file, &format!("rs-{file}"));
        go(&["upgrade", s(&by_go), kind]);
        {
            let db = open(&by_rust).expect("open");
            migrate(&db, &migrations(kind)).expect("migrate");
            check(&db).expect("check");
        }
        let go_dump = go(&["dump", s(&by_go)]);
        assert_same(&go_dump, &go(&["dump", s(&by_rust)]), file);
        let db = open(&by_rust).expect("open");
        assert_same(&go_dump, &dump(&db).expect("dump"), "read by Rust");
        let rows = go_dump.lines().filter(|l| l.starts_with("row ")).count();
        println!("{file}: {rows} rows equal after upgrade by each side");

        // Rust writes, updates and deletes with cascades; Go checks and writes; Rust again.
        if kind == "storage" {
            write(&db, "rust", 20).expect("write");
            db.execute_batch("DELETE FROM connections; DELETE FROM ade_tasks")
                .expect("delete");
            db.execute_batch("PRAGMA incremental_vacuum")
                .expect("vacuum");
            drop(db);
            go(&["check", s(&by_rust)]);
            go(&["write", s(&by_rust), "go-after"]);
            let db = open(&by_rust).expect("open");
            check(&db).expect("check after Go wrote");
            assert_eq!(go(&["count", s(&by_rust), "rust-"]).trim(), "20");
        } else {
            db.execute_batch("DELETE FROM review_session WHERE id % 2 = 0")
                .expect("delete");
            drop(db);
            go(&["check", s(&by_rust)]);
        }
    }
}

#[test]
fn new_database_matches_go() {
    let dir = tmp("new");
    for kind in ["storage", "review"] {
        let by_go = dir.join(format!("go-{kind}.db"));
        let by_rust = dir.join(format!("rs-{kind}.db"));
        go(&["upgrade", s(&by_go), kind]);
        let db = open(&by_rust).expect("open");
        migrate(&db, &migrations(kind)).expect("migrate");
        drop(db);
        assert_same(&go(&["dump", s(&by_go)]), &go(&["dump", s(&by_rust)]), kind);
    }
}

fn count(db: &Connection, sql: &str) -> i64 {
    db.query_row(sql, [], |r| r.get(0)).expect("count")
}

const REBUILD: &str = "-- kira:foreign-keys off
CREATE TABLE code_repos_new AS SELECT * FROM connections;
CREATE TABLE connections_copy AS SELECT * FROM connections;
DROP TABLE code_repos_new;
CREATE TABLE ade_tasks_keep AS SELECT * FROM ade_tasks;
DELETE FROM ade_tasks;
INSERT INTO ade_tasks SELECT * FROM ade_tasks_keep;
DROP TABLE ade_tasks_keep;
DROP TABLE connections_copy;
";

#[test]
fn foreign_keys_off_step_matches_go() {
    let dir = tmp("fkoff");
    let base = copy(&dir, "kira-new.db", "base.db");
    go(&["upgrade", s(&base), "storage"]);
    let last = migrations("storage").last().expect("steps").version;
    let children = "SELECT count(*) FROM ade_task_events";

    // With keys on, the step's DELETE cascades; the marker must keep the children.
    let on = dir.join("on.db");
    std::fs::copy(&base, &on).expect("copy");
    let db = open(&on).expect("open");
    let before = count(&db, children);
    assert!(before > 0);
    // The pragma is a no-op inside a transaction, so it must run before BEGIN.
    db.execute_batch("BEGIN; PRAGMA foreign_keys = OFF; DELETE FROM ade_tasks; COMMIT")
        .expect("cascade");
    assert_eq!(count(&db, children), 0, "order of pragma and BEGIN");
    drop(db);

    let by_go = dir.join("go.db");
    let by_rust = dir.join("rs.db");
    std::fs::copy(&base, &by_go).expect("copy");
    std::fs::copy(&base, &by_rust).expect("copy");
    let step_file = dir.join("step.sql");
    std::fs::write(&step_file, REBUILD).expect("step");
    go(&["upgrade", s(&by_go), "storage", s(&step_file)]);
    let db = open(&by_rust).expect("open");
    let mut all = migrations("storage");
    all.push(Step {
        version: last + 1,
        sql: REBUILD.into(),
    });
    migrate(&db, &all).expect("migrate");
    assert_eq!(count(&db, children), before, "children kept");
    assert_eq!(count(&db, "PRAGMA foreign_keys"), 1);

    // A step that breaks a reference rolls back and leaves keys on.
    all.push(Step {
        version: last + 2,
        sql: "-- kira:foreign-keys off\nDELETE FROM ade_tasks;\n".into(),
    });
    assert!(migrate(&db, &all).is_err());
    assert_eq!(count(&db, children), before);
    assert_eq!(count(&db, "PRAGMA foreign_keys"), 1);
    assert_eq!(count(&db, "SELECT version FROM schema_version"), last + 1);
    drop(db);
    assert_same(
        &go(&["dump", s(&by_go)]),
        &go(&["dump", s(&by_rust)]),
        "rebuild",
    );
}

fn line_from(child: &mut Child) -> String {
    let mut line = String::new();
    BufReader::new(child.stdout.take().expect("stdout"))
        .read_line(&mut line)
        .expect("read");
    line.trim().to_owned()
}

fn spawn(program: &Path, args: &[&str]) -> Child {
    Command::new(program)
        .args(args)
        .stdout(Stdio::piped())
        .spawn()
        .expect("spawn")
}

fn kill_with_wal(mut child: Child, db: &Path) {
    assert_eq!(line_from(&mut child), "committed");
    child.kill().expect("kill");
    child.wait().expect("wait");
    let wal = PathBuf::from(format!("{}-wal", s(db)));
    assert!(
        std::fs::metadata(wal).expect("wal file").len() > 0,
        "WAL left behind"
    );
}

#[test]
fn wal_left_by_a_killed_writer() {
    let dir = tmp("wal");
    let from_go = copy(&dir, "kira-new.db", "go.db");
    go(&["upgrade", s(&from_go), "storage"]);
    let from_rust = dir.join("rs.db");
    std::fs::copy(&from_go, &from_rust).expect("copy");

    kill_with_wal(spawn(peer(), &["walkill", s(&from_go)]), &from_go);
    let db = open(&from_go).expect("open");
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM settings WHERE key LIKE 'walkill-%'"
        ),
        50
    );
    check(&db).expect("check");

    let writer = Path::new(env!("CARGO_BIN_EXE_walwriter"));
    kill_with_wal(spawn(writer, &[s(&from_rust)]), &from_rust);
    assert_eq!(go(&["count", s(&from_rust), "walkill-"]).trim(), "50");
    go(&["check", s(&from_rust)]);
}

#[test]
fn locks_and_busy_timeout() {
    let dir = tmp("locks");
    let path = copy(&dir, "kira-new.db", "locks.db");
    go(&["upgrade", s(&path), "storage"]);
    let db = open(&path).expect("open");

    // Go holds the write lock for less than the timeout, then for more. The 5 s timeout can take
    // far longer by the clock (7 s and more on a macOS runner), so "more" leaves a wide margin.
    for (hold_ms, tag) in [("1500", "short"), ("15000", "long")] {
        let mut child = spawn(peer(), &["hold", s(&path), hold_ms]);
        assert_eq!(line_from(&mut child), "locked");
        assert!(count(&db, "SELECT count(*) FROM settings") > 0, "WAL read");
        let start = Instant::now();
        let result = write(&db, tag, 1);
        let waited = start.elapsed();
        println!("Go holds {hold_ms} ms: Rust waited {waited:?}, {result:?}");
        if tag == "short" {
            result.expect("write after Go committed");
            assert!(waited > Duration::from_millis(500));
        } else {
            let err = result.expect_err("busy");
            assert_eq!(
                err.sqlite_error_code(),
                Some(rusqlite::ErrorCode::DatabaseBusy)
            );
            assert!(waited >= Duration::from_millis(4900));
        }
        assert!(child.wait().expect("wait").success());
    }

    // The other way round.
    for (hold_ms, busy) in [(1500, false), (15000, true)] {
        let mut child = Command::new(peer())
            .args(["trywrite", s(&path)])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("spawn");
        let mut out = BufReader::new(child.stdout.take().expect("stdout"));
        let mut line = String::new();
        out.read_line(&mut line).expect("ready");
        db.execute_batch("BEGIN IMMEDIATE").expect("lock");
        child
            .stdin
            .take()
            .expect("stdin")
            .write_all(b"\n")
            .expect("go on");
        std::thread::sleep(Duration::from_millis(hold_ms));
        db.execute_batch("COMMIT").expect("commit");
        line.clear();
        out.read_line(&mut line).expect("result");
        child.wait().expect("wait");
        println!("Rust holds {hold_ms} ms: Go says {}", line.trim());
        assert_eq!(line.contains("SQLITE_BUSY"), busy, "{line}");
        assert_eq!(line.contains("<nil>"), !busy, "{line}");
        go(&["check", s(&path)]);
        db.execute("DELETE FROM settings WHERE key = 'go-try-000'", [])
            .expect("delete");
    }

    // Opening, not only writing, meets the lock: both sides set pragmas that need it.
    // Both opens wait out their timeout in turn under this one hold.
    let mut child = spawn(peer(), &["hold", s(&path), "30000"]);
    assert_eq!(line_from(&mut child), "locked");
    let start = Instant::now();
    let opened = open(&path).map(drop);
    println!(
        "Rust open while Go holds: {:?} after {:?}",
        opened,
        start.elapsed()
    );
    let start = Instant::now();
    let go_open = Command::new(peer())
        .args(["count", s(&path), "short"])
        .output()
        .expect("peer");
    println!(
        "Go open while Go holds: {} after {:?}",
        String::from_utf8_lossy(&go_open.stderr).trim(),
        start.elapsed()
    );
    assert!(opened.is_err() && !go_open.status.success());
    assert!(child.wait().expect("wait").success());
}

#[test]
fn online_backup_of_an_open_file() {
    let dir = tmp("backup");
    let path = copy(&dir, "kira-new.db", "live.db");
    go(&["upgrade", s(&path), "storage"]);
    let db = open(&path).expect("open");
    let rows = count(&db, "SELECT count(*) FROM settings");

    let mut holder = spawn(peer(), &["hold", s(&path), "1500"]);
    assert_eq!(line_from(&mut holder), "locked");
    let out = dir.join("backup.db");
    db.backup("main", &out, None::<fn(rusqlite::backup::Progress)>)
        .expect("backup");
    assert!(holder.wait().expect("wait").success());

    let copy = open(&out).expect("open backup");
    check(&copy).expect("check");
    assert_eq!(
        count(&copy, "SELECT count(*) FROM settings"),
        rows,
        "uncommitted row left out"
    );
    go(&["check", s(&out)]);
}

#[test]
fn compile_options() {
    let dir = tmp("options");
    let path = dir.join("o.db");
    let go_info = go(&["info", s(&path)]);
    let go_version = go_info
        .lines()
        .find_map(|l| l.strip_prefix("version "))
        .expect("version")
        .to_owned();
    let go_options: Vec<&str> = go_info
        .lines()
        .filter_map(|l| l.strip_prefix("option "))
        .collect();
    let db = open(&path).expect("open");
    let (version, options) = info(&db).expect("info");
    println!("SQLite: Go {go_version}, Rust {version}");
    for o in &go_options {
        if !options.iter().any(|x| x == o) {
            println!("only Go:   {o}");
        }
    }
    for o in &options {
        if !go_options.contains(&o.as_str()) {
            println!("only Rust: {o}");
        }
    }
    // Differs: Go's build never matches a blob. The one LIKE in use runs on a TEXT column of a
    // STRICT table, which holds no blob.
    assert!(go_info.lines().any(|l| l == "likeblob 0"));
    assert_eq!(count(&db, "SELECT x'616263' LIKE 'a%'"), 1);
}
