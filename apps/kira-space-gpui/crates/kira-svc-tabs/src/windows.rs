//! The `windows` rows: one per window open now or at the last quit.

use std::collections::HashSet;

use kira_service::{ServiceError, codes};
use kira_svc_store::{Connection, Transaction};
use kira_wire::appstorage::{WindowBounds, WindowRecord};
use rusqlite::{OptionalExtension, params};

use crate::error::internal;
use crate::sql;

fn no_such(key: &str) -> ServiceError {
    ServiceError::new(
        codes::INTERNAL,
        format!("appstorage/windows: {key}: no such window"),
    )
}

/// `stored` if it is one of `modes`, else the first of them: a hand-edited database or a removed
/// module must never fail a window's open.
fn normalize<'a>(stored: &str, modes: &[&'a str]) -> &'a str {
    modes
        .iter()
        .copied()
        .find(|mode| *mode == stored)
        .or_else(|| modes.first().copied())
        .unwrap_or_default()
}

/// The module `key`'s window is in. `modes` lists every one, the default first.
pub fn mode(conn: &Connection, key: &str, modes: &[&str]) -> Result<String, ServiceError> {
    let stored: Option<String> = conn
        .query_row(sql::WINDOW_MODE, [key], |row| row.get(0))
        .optional()
        .map_err(|e| internal(&format!("appstorage/windows: get mode {key}"), e))?;
    match stored {
        Some(stored) => Ok(normalize(&stored, modes).to_owned()),
        None => Err(no_such(key)),
    }
}

pub fn set_mode(
    conn: &Connection,
    key: &str,
    mode: &str,
    modes: &[&str],
) -> Result<(), ServiceError> {
    let changed = conn
        .execute(sql::WINDOW_SET_MODE, params![key, normalize(mode, modes)])
        .map_err(|e| internal(&format!("appstorage/windows: update mode {key}"), e))?;
    if changed == 0 {
        return Err(no_such(key));
    }
    Ok(())
}

pub fn exists(conn: &Connection, key: &str) -> Result<bool, ServiceError> {
    conn.query_row(sql::WINDOW_EXISTS, [key], |row| row.get(0))
        .map_err(|e| internal(&format!("appstorage/windows: exists {key}"), e))
}

fn encode(bounds: &WindowBounds) -> Result<String, ServiceError> {
    serde_json::to_string(bounds).map_err(|e| internal("appstorage/windows: encode bounds", e))
}

/// Inserts a record whose key the shell made. `mode` takes the column's default.
pub fn create(conn: &Connection, record: &WindowRecord) -> Result<(), ServiceError> {
    let refused = |why: String| ServiceError::new(codes::INTERNAL, format!("repos: {why}"));
    if record.key.is_empty() {
        return Err(refused("model: window: key is required".to_owned()));
    }
    if record.order < 0 {
        return Err(refused(format!(
            "model: window {:?}: order must be >= 0",
            record.key
        )));
    }
    let bounds = record.bounds.as_ref().map(encode).transpose()?;
    conn.execute(
        sql::WINDOW_INSERT,
        params![record.key, record.order, bounds],
    )
    .map_err(|e| internal(&format!("appstorage/windows: insert {}", record.key), e))?;
    Ok(())
}

/// Every record in order, review windows included. Bounds that do not parse are left out.
pub fn list_all(conn: &Connection) -> Result<Vec<WindowRecord>, ServiceError> {
    let query = |e| internal("appstorage/windows: query", e);
    let mut statement = conn.prepare_cached(sql::WINDOWS_ALL).map_err(query)?;
    let rows = statement
        .query_map([], |row| {
            let bounds: Option<String> = row.get(2)?;
            Ok(WindowRecord {
                key: row.get(0)?,
                order: row.get(1)?,
                bounds: bounds.and_then(|text| serde_json::from_str(&text).ok()),
            })
        })
        .map_err(query)?;
    rows.collect::<Result<_, _>>()
        .map_err(|e| internal("appstorage/windows: scan", e))
}

/// The windows to open again: review windows are left to their own restore.
pub fn list(conn: &Connection) -> Result<Vec<WindowRecord>, ServiceError> {
    let mut windows = list_all(conn)?;
    let review = |e| internal("repos: list review window keys", e);
    let mut statement = conn.prepare_cached(sql::WINDOWS_REVIEW).map_err(review)?;
    let keys = statement
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(review)?
        .collect::<Result<HashSet<_>, _>>()
        .map_err(review)?;
    windows.retain(|window| !keys.contains(&window.key));
    Ok(windows)
}

/// Its tabs go with it, by the schema's cascade.
pub fn delete(conn: &Connection, key: &str) -> Result<(), ServiceError> {
    conn.execute(sql::WINDOW_DELETE, [key])
        .map_err(|e| internal(&format!("appstorage/windows: delete {key}"), e))?;
    Ok(())
}

/// A new row after the last one.
pub fn append(
    tx: &Transaction<'_>,
    key: &str,
    bounds: Option<WindowBounds>,
) -> Result<WindowRecord, ServiceError> {
    let order = tx
        .query_row(sql::WINDOW_NEXT_ORDER, [], |row| row.get(0))
        .map_err(|e| internal("appstorage/windows: next order", e))?;
    let record = WindowRecord {
        key: key.to_owned(),
        order,
        bounds,
    };
    create(tx, &record)?;
    Ok(record)
}

/// A row for `key` after the last one, if it has none. One transaction, so two calls for a new
/// key cannot both insert.
pub fn ensure(tx: &Transaction<'_>, key: &str) -> Result<(), ServiceError> {
    let present: bool = tx
        .query_row(sql::WINDOW_EXISTS, [key], |row| row.get(0))
        .map_err(|e| internal(&format!("appstorage/windows: ensure exists {key}"), e))?;
    if present {
        return Ok(());
    }
    let order: i64 = tx
        .query_row(sql::WINDOW_NEXT_ORDER, [], |row| row.get(0))
        .map_err(|e| internal("appstorage/windows: ensure max order", e))?;
    tx.execute(sql::WINDOW_INSERT, params![key, order, None::<String>])
        .map_err(|e| internal(&format!("appstorage/windows: ensure insert {key}"), e))?;
    Ok(())
}

pub fn set_bounds(conn: &Connection, key: &str, bounds: &WindowBounds) -> Result<(), ServiceError> {
    let changed = conn
        .execute(sql::WINDOW_SET_BOUNDS, params![key, encode(bounds)?])
        .map_err(|e| internal(&format!("appstorage/windows: update {key}"), e))?;
    if changed == 0 {
        return Err(no_such(key));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use kira_svc_store::steps::KIRA;
    use kira_svc_store::testkit::fresh;

    use super::*;

    #[test]
    fn a_new_window_follows_the_last_and_reads_back() {
        let mut conn = fresh(KIRA).unwrap();
        let tx = conn.transaction().unwrap();
        ensure(&tx, "a").unwrap();
        ensure(&tx, "b").unwrap();
        ensure(&tx, "a").unwrap();
        tx.commit().unwrap();
        let bounds = WindowBounds {
            x: 1.0,
            y: 2.0,
            width: 3.0,
            height: 4.0,
        };
        set_bounds(&conn, "b", &bounds).unwrap();
        let windows = list(&conn).unwrap();
        assert_eq!(
            windows
                .iter()
                .map(|w| (w.key.as_str(), w.order))
                .collect::<Vec<_>>(),
            [("a", 0), ("b", 1)]
        );
        assert_eq!(windows[1].bounds, Some(bounds));
        set_mode(&conn, "a", "gone", &["git", "ade"]).unwrap();
        assert_eq!(mode(&conn, "a", &["git", "ade"]).unwrap(), "git");
        assert_eq!(
            set_mode(&conn, "c", "git", &["git"]).unwrap_err().message,
            "appstorage/windows: c: no such window"
        );
    }
}
