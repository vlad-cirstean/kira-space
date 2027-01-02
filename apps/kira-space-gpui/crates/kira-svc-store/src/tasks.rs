//! What other parts ask about the task board's rows.

use rusqlite::Connection;

use crate::sql;

/// The id of every task.
pub fn task_ids(conn: &Connection) -> Result<Vec<String>, rusqlite::Error> {
    conn.prepare_cached(sql::TASK_IDS)?
        .query_map([], |row| row.get(0))?
        .collect()
}
