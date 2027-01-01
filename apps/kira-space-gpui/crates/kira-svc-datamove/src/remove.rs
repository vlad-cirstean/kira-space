//! Removes from `kira.db` only what is found equal in the data file.

use rusqlite::Transaction;

use crate::error::Error;
use crate::sql;
use crate::tables::Table;

pub(crate) fn rows(tx: &Transaction<'_>, tables: &[Table]) -> Result<(), Error> {
    for table in tables {
        tx.execute(&sql::remove(table), [])?;
    }
    Ok(())
}
