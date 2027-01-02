//! The rows of the log.

use std::time::Duration;

use jiff::{Span, ZonedDateTime};
use kira_base::time;
use kira_service::ServiceError;
use kira_svc_store::Connection;
use kira_wire::oplog::{Record, Step};
use rusqlite::{Row, params};

use crate::record::category;
use crate::sql;

/// The bounds of every row that is no database operation.
const RETENTION: Duration = Duration::from_secs(30 * 24 * 60 * 60);
const MAX_ROWS: i64 = 5000;
/// The count of database operation rows kept; their age bound is the user's.
const DB_MAX_ROWS: i64 = 20_000;

pub(crate) fn upsert(conn: &Connection, record: &Record) -> Result<(), ServiceError> {
    let steps = serde_json::to_string(&record.steps)?;
    let started = time::iso_to_ms(&record.started_at)?;
    conn.prepare_cached(sql::UPSERT)?.execute(params![
        record.id,
        started,
        record.duration_ms,
        record.category,
        record.kind,
        record.status,
        record.module,
        record.trigger,
        record.source,
        record.subject,
        record.repo_root,
        record.repo_name,
        record.task_id,
        record.parent_id,
        record.command,
        record.error,
        steps,
        record.steps_dropped,
        record.background,
        record.repeat,
        record.connection_id,
        record.tab_id,
        record.rows,
        record.command_truncated,
        record.path,
    ])?;
    Ok(())
}

fn record(row: &Row<'_>) -> rusqlite::Result<(Record, String)> {
    let record = Record {
        id: row.get(0)?,
        started_at: time::ms_to_iso(row.get(1)?),
        duration_ms: row.get(2)?,
        category: row.get(3)?,
        kind: row.get(4)?,
        status: row.get(5)?,
        module: row.get(6)?,
        trigger: row.get(7)?,
        source: row.get(8)?,
        subject: row.get(9)?,
        repo_root: row.get(10)?,
        repo_name: row.get(11)?,
        task_id: row.get(12)?,
        parent_id: row.get(13)?,
        command: row.get(14)?,
        error: row.get(15)?,
        steps: Vec::new(),
        steps_dropped: row.get(17)?,
        background: row.get(18)?,
        repeat: row.get(19)?,
        cancellable: false,
        connection_id: row.get(20)?,
        tab_id: row.get(21)?,
        rows: row.get(22)?,
        command_truncated: row.get(23)?,
        path: row.get(24)?,
        delay_ms: None,
    };
    Ok((record, row.get(16)?))
}

/// Up to `limit` rows, newest first.
pub(crate) fn recent(conn: &Connection, limit: usize) -> Result<Vec<Record>, ServiceError> {
    let limit = i64::try_from(limit).unwrap_or(i64::MAX);
    let mut statement = conn.prepare(sql::RECENT)?;
    let mut out = Vec::new();
    for row in statement.query_map([limit], record)? {
        let (mut record, steps) = row?;
        let steps: Option<Vec<Step>> = serde_json::from_str(&steps)?;
        record.steps = steps.unwrap_or_default();
        out.push(record);
    }
    Ok(out)
}

fn prune_rows(
    conn: &Connection,
    age: &str,
    count: &str,
    cutoff_ms: i64,
    max_rows: i64,
) -> Result<(), ServiceError> {
    conn.execute(age, params![category::DB, cutoff_ms])?;
    conn.execute(count, params![category::DB, max_rows])?;
    Ok(())
}

/// Deletes rows older than 30 days, then the oldest beyond 5,000; database rows have their own
/// bounds.
pub(crate) fn prune(conn: &Connection, now: &ZonedDateTime) -> Result<(), ServiceError> {
    let cutoff = now.timestamp().checked_sub(RETENTION)?.as_millisecond();
    prune_rows(
        conn,
        sql::PRUNE_AGE_OTHER,
        sql::PRUNE_COUNT_OTHER,
        cutoff,
        MAX_ROWS,
    )
}

pub(crate) fn prune_db(
    conn: &Connection,
    now: &ZonedDateTime,
    days: i64,
) -> Result<(), ServiceError> {
    let cutoff = now
        .checked_sub(Span::new().try_days(days)?)?
        .timestamp()
        .as_millisecond();
    prune_rows(
        conn,
        sql::PRUNE_AGE_CATEGORY,
        sql::PRUNE_COUNT_CATEGORY,
        cutoff,
        DB_MAX_ROWS,
    )
}

/// Rows left running by a quit become errors carrying `message`.
pub(crate) fn reconcile(conn: &Connection, message: &str) -> Result<(), ServiceError> {
    conn.execute(sql::RECONCILE, [message])?;
    Ok(())
}

/// The connections that stored rows name.
pub fn connection_ids(conn: &Connection) -> Result<Vec<String>, rusqlite::Error> {
    conn.prepare_cached(sql::CONNECTIONS)?
        .query_map([], |row| row.get(0))?
        .collect()
}

pub(crate) fn forget_connections(conn: &Connection, ids: &[String]) -> Result<(), ServiceError> {
    conn.execute(sql::FORGET_CONNECTIONS, [serde_json::to_string(ids)?])?;
    Ok(())
}
