//! One row per leaf, `<section>.<key>` with a JSON value, in `settings` and `ui_layout`.

use std::collections::HashMap;

use kira_svc_store::Connection;
use serde::Serialize;
use serde::de::DeserializeOwned;

/// The stored JSON text of every leaf.
pub(crate) type Leaves = HashMap<String, String>;

pub(crate) fn read(conn: &Connection, sql: &str) -> rusqlite::Result<Leaves> {
    let mut statement = conn.prepare(sql)?;
    let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
    rows.collect()
}

pub(crate) fn put(
    conn: &Connection,
    sql: &str,
    key: &str,
    value: &impl Serialize,
) -> Result<(), kira_service::ServiceError> {
    let encoded = serde_json::to_string(value)?;
    conn.execute(sql, [key, &encoded])?;
    Ok(())
}

/// The value of `key`; `None` when absent or when it does not parse. A stored `null` is the zero
/// value.
pub(crate) fn parse<T: DeserializeOwned + Default>(stored: &Leaves, key: &str) -> Option<T> {
    let value: Option<T> = serde_json::from_str(stored.get(key)?).ok()?;
    Some(value.unwrap_or_default())
}

/// A row that does not parse stays at its default.
pub(crate) fn leaf<T: DeserializeOwned + Default>(stored: &Leaves, key: &str, into: &mut T) {
    if let Some(value) = parse(stored, key) {
        *into = value;
    }
}

/// [`leaf`] that also keeps the default for a value out of range.
pub(crate) fn leaf_valid<T: DeserializeOwned + Default>(
    stored: &Leaves,
    key: &str,
    into: &mut T,
    valid: impl FnOnce(&T) -> bool,
) {
    if let Some(value) = parse(stored, key)
        && valid(&value)
    {
        *into = value;
    }
}
