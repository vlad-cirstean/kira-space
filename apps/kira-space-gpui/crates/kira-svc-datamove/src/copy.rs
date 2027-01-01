//! Copies the rows that move into the attached file, rowids kept: equal times are ordered by them.

use rusqlite::{Connection, OptionalExtension as _};

use crate::error::Error;
use crate::sql;
use crate::tables::Table;

/// One transaction. Foreign keys are off, so a child may come before its parent; the check at the
/// end finds a child that has none.
pub(crate) fn rows(conn: &Connection, tables: &[Table]) -> Result<(), Error> {
    let tx = conn.unchecked_transaction()?;
    for table in tables {
        tx.execute(&sql::copy(table), [])?;
    }
    let orphan = tx
        .query_row(sql::FOREIGN_KEY_CHECK, [], |row| {
            Ok(Error::Violation {
                table: row.get(0)?,
                rowid: row.get(1)?,
            })
        })
        .optional()?;
    if let Some(orphan) = orphan {
        return Err(orphan);
    }
    tx.commit()?;
    Ok(())
}
