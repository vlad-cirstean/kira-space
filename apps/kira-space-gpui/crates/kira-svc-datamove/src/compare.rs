//! Whether the data file holds exactly the rows of `kira.db` that move. Both are read in key order
//! once; nothing is built on the side.

use rusqlite::{Connection, OptionalExtension as _};

use crate::error::Error;
use crate::sql;
use crate::tables::Table;

pub(crate) fn files(conn: &Connection, tables: &[Table]) -> Result<(), Error> {
    for table in tables {
        let differing = conn
            .query_row(&sql::differing(table), [], |row| {
                let rowid = row.get(0)?;
                let mut column = None;
                if !row.get::<_, bool>(1)? {
                    for (i, found) in table.columns.iter().enumerate() {
                        if row.get::<_, bool>(i + 2)? {
                            column = Some(found.name.clone());
                            break;
                        }
                    }
                }
                Ok((rowid, column))
            })
            .optional()?;
        let found = match differing {
            Some(found) => Some(found),
            None => conn
                .query_row(&sql::extra(table), [], |row| row.get(0))
                .optional()?
                .map(|rowid| (rowid, None)),
        };
        if let Some((rowid, column)) = found {
            return Err(Error::Differs {
                table: table.name.clone(),
                rowid,
                column,
            });
        }
    }
    Ok(())
}
