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
    conn.execute_batch(sql::INCREMENTAL_VACUUM)?;
    tracing::info!(
        scope = "storage/maintenance",
        freed_bytes = freed,
        "reclaimed freed pages"
    );
    Ok(())
}
