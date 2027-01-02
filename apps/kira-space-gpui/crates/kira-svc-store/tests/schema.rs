//! The upgrade steps: refusals, rollback, and the schema they end in.

use std::collections::BTreeMap;

use kira_svc_store::steps::{KIRA, Step};
use kira_svc_store::{Connection, Error, migrate, testkit};

/// The schema the Go app's migrations end in.
const GOLDEN: &str = include_str!("testdata/schema.sql");

fn step(version: i64, sql: &'static str) -> Step {
    Step {
        version,
        name: "t",
        sql,
    }
}

fn column<T: rusqlite::types::FromSql>(
    conn: &Connection,
    sql: &str,
) -> Result<Vec<T>, rusqlite::Error> {
    conn.prepare(sql)?
        .query_map([], |row| row.get(0))?
        .collect()
}

#[test]
fn a_database_outside_the_known_versions_is_refused() {
    let steps = [
        step(90, "CREATE TABLE a (id INTEGER) STRICT;"),
        step(91, "CREATE TABLE b (id INTEGER) STRICT;"),
    ];
    let mut at = testkit::fresh(&steps[..1]).unwrap();
    migrate(&mut at, &steps[..1], &|_| {}).unwrap();
    migrate(&mut at, &steps, &|_| {}).unwrap();

    let mut old = testkit::fresh(&[step(82, "CREATE TABLE a (id INTEGER) STRICT;")]).unwrap();
    let refused = migrate(&mut old, &steps, &|_| {});
    assert!(
        matches!(
            refused,
            Err(Error::TooOld {
                found: 82,
                baseline: 90
            })
        ),
        "{refused:?}"
    );
    let refused = migrate(&mut at, &steps[..1], &|_| {});
    assert!(
        matches!(
            refused,
            Err(Error::TooNew {
                found: 91,
                known: 90
            })
        ),
        "{refused:?}"
    );
}

#[test]
fn a_step_that_leaves_an_orphan_rolls_back_whole() {
    let tables = step(
        1,
        "CREATE TABLE p (id TEXT PRIMARY KEY) STRICT;\
         CREATE TABLE c (pid TEXT REFERENCES p (id)) STRICT;",
    );
    let orphan = step(
        2,
        "-- kira:foreign-keys off\nINSERT INTO c (pid) VALUES ('missing');",
    );
    let mut conn = testkit::fresh(&[tables]).unwrap();
    let refused = migrate(&mut conn, &[tables, orphan], &|_| {});
    assert!(
        matches!(refused, Err(Error::Violation { .. })),
        "{refused:?}"
    );
    assert_eq!(
        column::<i64>(&conn, "SELECT version FROM schema_version").unwrap(),
        [1]
    );
    assert_eq!(column::<i64>(&conn, "SELECT count(*) FROM c").unwrap(), [0]);
    assert_eq!(column::<i64>(&conn, "PRAGMA foreign_keys").unwrap(), [1]);
}

#[test]
fn a_fresh_database_has_the_golden_schema() {
    let conn = testkit::fresh(KIRA).unwrap();
    let objects: Vec<String> = column(
        &conn,
        "SELECT sql FROM sqlite_master WHERE sql IS NOT NULL AND name NOT LIKE 'sqlite_%' \
         ORDER BY CASE type WHEN 'table' THEN 0 ELSE 1 END, name",
    )
    .unwrap();
    let dumped: String = objects
        .iter()
        .map(|sql| {
            let lines: Vec<&str> = sql.trim().split('\n').collect();
            let last = lines.len() - 1;
            let trimmed = lines.iter().enumerate().map(|(i, line)| {
                if i < last {
                    line.trim_end_matches([' ', '\t'])
                } else {
                    line
                }
            });
            trimmed.collect::<Vec<_>>().join("\n") + ";\n\n"
        })
        .collect();
    assert_eq!(dumped, GOLDEN);
}

#[test]
fn every_table_is_strict_and_every_foreign_key_is_indexed() {
    let conn = testkit::fresh(KIRA).unwrap();
    assert_eq!(column::<i64>(&conn, "PRAGMA foreign_keys").unwrap(), [1]);
    let loose: Vec<String> = column(
        &conn,
        "SELECT name FROM pragma_table_list WHERE schema = 'main' AND type = 'table' \
         AND name NOT LIKE 'sqlite_%' AND name <> 'schema_version' AND strict = 0",
    )
    .unwrap();
    assert!(loose.is_empty(), "not STRICT: {loose:?}");

    let tables: Vec<String> = column(
        &conn,
        "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'",
    )
    .unwrap();
    for table in tables {
        let mut keys = BTreeMap::<i64, Vec<String>>::new();
        let mut query = conn
            .prepare("SELECT id, \"from\" FROM pragma_foreign_key_list(?1) ORDER BY id, seq")
            .unwrap();
        let rows = query
            .query_map([&table], |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
            })
            .unwrap();
        for row in rows {
            let (id, from) = row.unwrap();
            keys.entry(id).or_default().push(from);
        }
        // Every index, and the primary key, as its columns in order.
        let mut indexes: Vec<Vec<String>> = vec![
            column(
                &conn,
                &format!("SELECT name FROM pragma_table_info('{table}') WHERE pk > 0 ORDER BY pk"),
            )
            .unwrap(),
        ];
        let names: Vec<String> = column(
            &conn,
            &format!("SELECT name FROM pragma_index_list('{table}')"),
        )
        .unwrap();
        for name in names {
            indexes.push(
                column(
                    &conn,
                    &format!(
                        "SELECT coalesce(name, '') FROM pragma_index_info('{name}') ORDER BY seqno"
                    ),
                )
                .unwrap(),
            );
        }
        for key in keys.into_values() {
            let leads = |index: &Vec<String>| {
                index.len() >= key.len() && index[..key.len()].iter().all(|c| key.contains(c))
            };
            assert!(
                indexes.iter().any(leads),
                "{table}: no index leads with {key:?}"
            );
        }
    }
}

/// The task status step rewrites the owner's event log by hand-written SQL.
#[test]
fn the_task_status_step_keeps_the_words() {
    let before = KIRA.iter().take_while(|step| step.version <= 153).count();
    let mut conn = testkit::fresh(&KIRA[..before]).unwrap();
    conn.pragma_update(None, "foreign_keys", false).unwrap();
    let long = "the payments team to confirm the rounding rules";
    let events = [
        (
            "a",
            "waiting.set",
            "orchestrator",
            r#"{"waitingOn":"review"}"#,
        ),
        ("a", "waiting.set", "step", r#"{"waitingOn":"CI"}"#),
        (
            "b",
            "status.set",
            "orchestrator",
            r#"{"status":"reviewing","waitingOn":"vendor"}"#,
        ),
        (
            "c",
            "waiting.set",
            "user",
            r#"{"waitingOn":"the payments team to confirm the rounding rules"}"#,
        ),
        ("d", "waiting.set", "user", r#"{"waitingOn":"legal"}"#),
        (
            "d",
            "status.set",
            "orchestrator",
            r#"{"status":"old words"}"#,
        ),
        ("e", "waiting.set", "step", r#"{"waitingOn":"CI"}"#),
    ];
    for (i, (task, kind, role, data)) in events.iter().enumerate() {
        conn.execute(
            "INSERT INTO ade_task_events (id, task_id, at, kind, actor_role, data) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            rusqlite::params![(i + 1).to_string(), task, i as i64, kind, role, data],
        )
        .unwrap();
    }
    // The events have no task row, which a later step with foreign keys off would refuse.
    let rewritten = KIRA.iter().take_while(|step| step.version <= 154).count();
    migrate(&mut conn, &KIRA[..rewritten], &|_| {}).unwrap();

    // A task's status: the text of its newest line that no step agent wrote.
    let status: BTreeMap<String, String> = conn
        .prepare(
            "SELECT task_id, coalesce(json_extract(data, '$.text'), '') FROM ade_task_events \
             WHERE kind = 'status.set' AND actor_role <> 'step' ORDER BY rowid",
        )
        .unwrap()
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    let want = [("a", "review"), ("b", "vendor"), ("c", long), ("d", "")];
    let want: BTreeMap<String, String> = want
        .into_iter()
        .map(|(task, text)| (task.to_owned(), text.to_owned()))
        .collect();
    assert_eq!(status, want);
    let words: Vec<String> = column(
        &conn,
        "SELECT json_extract(data, '$.status') FROM ade_task_events WHERE id = '6'",
    )
    .unwrap();
    assert_eq!(words, ["old words"]);
}
