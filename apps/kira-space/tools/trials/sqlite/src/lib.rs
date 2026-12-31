//! SQLite trial: the app's pragmas, migration runner and a dump matching the Go peer's.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use rusqlite::{Connection, Result};

const FOREIGN_KEYS_OFF: &str = "-- kira:foreign-keys off";

pub struct Step {
    pub version: i64,
    pub sql: String,
}

/// Every `NNNN_name.sql` in `dir`, in version order.
pub fn steps(dir: &Path) -> Vec<Step> {
    let mut out: Vec<Step> = std::fs::read_dir(dir)
        .expect("migration dir")
        .filter_map(|e| {
            let path: PathBuf = e.expect("entry").path();
            let name = path.file_name()?.to_str()?;
            if !name.ends_with(".sql") {
                return None;
            }
            Some(Step {
                version: name.split('_').next()?.parse().ok()?,
                sql: std::fs::read_to_string(&path).expect("migration"),
            })
        })
        .collect();
    out.sort_by_key(|s| s.version);
    out
}

/// Opens with the pragmas the Go app sets. `auto_vacuum` only takes on an empty file, so it goes
/// before the journal mode writes the first page.
pub fn open(path: &Path) -> Result<Connection> {
    let db = Connection::open(path)?;
    db.busy_timeout(Duration::from_millis(5000))?;
    db.execute_batch("PRAGMA auto_vacuum = INCREMENTAL")?;
    db.query_row("PRAGMA journal_mode = WAL", [], |_| Ok(()))?;
    db.execute_batch("PRAGMA synchronous = NORMAL; PRAGMA foreign_keys = ON")?;
    db.query_row("PRAGMA journal_size_limit = 4194304", [], |_| Ok(()))?;
    Ok(db)
}

fn current_version(db: &Connection) -> Result<i64> {
    db.execute_batch("CREATE TABLE IF NOT EXISTS schema_version (version INTEGER NOT NULL)")?;
    match db.query_row("SELECT version FROM schema_version LIMIT 1", [], |r| {
        r.get(0)
    }) {
        Err(rusqlite::Error::QueryReturnedNoRows) => {
            db.execute_batch("INSERT INTO schema_version (version) VALUES (0)")?;
            Ok(0)
        }
        other => other,
    }
}

fn apply(db: &Connection, step: &Step, check_keys: bool) -> Result<()> {
    let tx = db.unchecked_transaction()?;
    tx.execute_batch(&step.sql)?;
    if check_keys {
        let broken = tx.prepare("PRAGMA foreign_key_check")?.exists([])?;
        if broken {
            return Err(rusqlite::Error::SqliteFailure(
                rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CONSTRAINT_FOREIGNKEY),
                Some("foreign key violation".into()),
            ));
        }
    }
    tx.execute("UPDATE schema_version SET version = ?1", [step.version])?;
    tx.commit()
}

/// Port of the Go runner: one transaction a step, foreign keys switched outside it.
pub fn migrate(db: &Connection, steps: &[Step]) -> Result<()> {
    let current = current_version(db)?;
    for step in steps.iter().filter(|s| s.version > current) {
        if step.sql.lines().next().map(str::trim) != Some(FOREIGN_KEYS_OFF) {
            apply(db, step, false)?;
            continue;
        }
        db.execute_batch("PRAGMA foreign_keys = OFF")?;
        let applied = apply(db, step, true);
        db.execute_batch("PRAGMA foreign_keys = ON")?;
        applied?;
    }
    Ok(())
}

fn strings(db: &Connection, sql: &str) -> Result<Vec<Vec<String>>> {
    let mut stmt = db.prepare(sql)?;
    let n = stmt.column_count();
    let rows = stmt.query_map([], |r| {
        (0..n)
            .map(|i| {
                Ok(match r.get::<_, rusqlite::types::Value>(i)? {
                    rusqlite::types::Value::Null => String::new(),
                    rusqlite::types::Value::Integer(v) => v.to_string(),
                    rusqlite::types::Value::Real(v) => v.to_string(),
                    rusqlite::types::Value::Text(v) => v,
                    rusqlite::types::Value::Blob(v) => String::from_utf8_lossy(&v).into_owned(),
                })
            })
            .collect()
    })?;
    rows.collect()
}

fn quote(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

/// Same text as `sqlitepeer dump`.
pub fn dump(db: &Connection) -> Result<String> {
    let mut out = String::new();
    for p in [
        "auto_vacuum",
        "journal_mode",
        "encoding",
        "page_size",
        "user_version",
    ] {
        let v = strings(db, &format!("PRAGMA {p}"))?;
        let _ = writeln!(out, "pragma {p} {}", v[0][0]);
    }
    for r in strings(
        db,
        "SELECT type, name, tbl_name, hex(coalesce(sql,'')) FROM sqlite_master ORDER BY type, name",
    )? {
        let _ = writeln!(out, "schema {}", r.join(" "));
    }
    let tables = strings(
        db,
        r"SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite\_%' ESCAPE '\' ORDER BY name",
    )?;
    for t in tables.iter().map(|r| &r[0]) {
        let cols = strings(
            db,
            &format!(
                "SELECT name FROM pragma_table_xinfo('{}')",
                t.replace('\'', "''")
            ),
        )?;
        let exprs: Vec<String> = cols
            .iter()
            .map(|c| format!("typeof({0})||':'||hex({0})", quote(&c[0])))
            .collect();
        let order: Vec<String> = (1..=cols.len()).map(|i| i.to_string()).collect();
        for r in strings(
            db,
            &format!(
                "SELECT {} FROM {} ORDER BY {}",
                exprs.join(","),
                quote(t),
                order.join(",")
            ),
        )? {
            let _ = writeln!(out, "row {t} {}", r.join("|"));
        }
    }
    Ok(out)
}

/// `integrity_check` and `foreign_key_check`, both clean.
pub fn check(db: &Connection) -> Result<()> {
    let integrity = strings(db, "PRAGMA integrity_check")?;
    assert_eq!(integrity, [["ok"]], "integrity_check");
    let keys = strings(db, "PRAGMA foreign_key_check")?;
    assert!(keys.is_empty(), "foreign_key_check: {keys:?}");
    Ok(())
}

/// The SQLite version and compile options.
pub fn info(db: &Connection) -> Result<(String, Vec<String>)> {
    let version = strings(db, "SELECT sqlite_version()")?.remove(0).remove(0);
    let options = strings(db, "PRAGMA compile_options")?
        .into_iter()
        .map(|mut r| r.remove(0))
        .collect();
    Ok((version, options))
}

/// Inserts `n` settings rows named `<tag>-NNN`, one commit each.
pub fn write(db: &Connection, tag: &str, n: usize) -> Result<()> {
    for i in 0..n {
        db.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)",
            [
                format!("{tag}-{i:03}"),
                r#"{"by":"rust","text":"héllo 猫"}"#.into(),
            ],
        )?;
    }
    Ok(())
}
