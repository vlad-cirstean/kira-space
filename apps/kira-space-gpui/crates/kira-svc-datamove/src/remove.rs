//! Removes from `kira.db` only what is found equal in the data file. A row of a shared table
//! left over fails the step, as the step itself does for a table it drops.

use rusqlite::Transaction;

use crate::error::Error;
use crate::sql;
use crate::tables::Table;

pub(crate) fn rows(tx: &Transaction<'_>, tables: &[Table]) -> Result<(), Error> {
    for table in tables {
        tx.execute(&sql::remove(table), [])?;
        if table.split.is_some() && tx.query_row(&sql::has_selected(table), [], |row| row.get(0))? {
            return Err(Error::Changed {
                table: table.name.clone(),
            });
        }
    }
    Ok(())
}
