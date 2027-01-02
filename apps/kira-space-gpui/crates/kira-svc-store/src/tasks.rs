//! What other parts ask about the task board's rows.

use rusqlite::Connection;

use crate::sql;

/// The one column of every row `statement` gives.
pub fn ids(conn: &Connection, statement: &str) -> Result<Vec<String>, rusqlite::Error> {
    conn.prepare_cached(statement)?
        .query_map([], |row| row.get(0))?
        .collect()
}

/// The id of every task.
pub fn task_ids(conn: &Connection) -> Result<Vec<String>, rusqlite::Error> {
    ids(conn, sql::TASK_IDS)
}
