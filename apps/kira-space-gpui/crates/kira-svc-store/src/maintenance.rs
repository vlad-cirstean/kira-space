//! Housekeeping on the whole database file.

use rusqlite::Connection;

use crate::sql;

/// Below this, moving pages is churn.
const THRESHOLD: i64 = 16 << 20;

/// Returns freed pages to the system once they are worth it. A database made before
/// `auto_vacuum` INCREMENTAL keeps them.
pub fn reclaim(conn: &Connection) -> Result<(), rusqlite::Error> {
    let number = |sql| conn.query_row(sql, [], |row| row.get::<_, i64>(0));
    if number(sql::AUTO_VACUUM)? != 2 {
        return Ok(());
    }
    let freed = number(sql::FREE_PAGES)? * number(sql::PAGE_SIZE)?;
    if freed <= THRESHOLD {
        return Ok(());
    }
    // SQLite frees one page per step of this statement, so it is stepped to its end.
    let mut statement = conn.prepare(sql::INCREMENTAL_VACUUM)?;
    let mut rows = statement.query([])?;
    while rows.next()?.is_some() {}
    tracing::info!(
        scope = "storage/maintenance",
        freed_bytes = freed,
        "reclaimed freed pages"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reclaim_returns_every_freed_page() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "PRAGMA auto_vacuum=INCREMENTAL;
             CREATE TABLE t(b);
             INSERT INTO t VALUES (zeroblob(20 << 20));
             DELETE FROM t;",
        )
        .unwrap();
        reclaim(&conn).unwrap();
        let free: i64 = conn
            .query_row(sql::FREE_PAGES, [], |row| row.get(0))
            .unwrap();
        assert_eq!(free, 0);
    }
}
